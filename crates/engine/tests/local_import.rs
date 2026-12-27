//! Dropping a local file (`file://` URL) imports it into the download
//! folder by copying, even when its name looks like a manifest.

use dm_engine::manager::DownloadManager;
use dm_engine::model::{Download, DownloadStatus};
use dm_engine::storage::Storage;

use std::path::Path;
use std::time::{Duration, Instant};

async fn wait_done(mgr: &DownloadManager, id: &str, timeout: Duration) -> Download {
    let deadline = Instant::now() + timeout;
    loop {
        let d = mgr.get(id).expect("row still exists");
        if matches!(
            d.status,
            DownloadStatus::Completed | DownloadStatus::Error | DownloadStatus::Canceled
        ) {
            return d;
        }
        assert!(Instant::now() < deadline, "download did not finish: {d:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn add(mgr: &DownloadManager, dir: &Path, source: &Path, name: &str) -> String {
    let url = dm_engine::model::file_url_for_path(source).expect("file url");
    let mut d = Download::new(url);
    d.filename = name.to_string();
    d.save_path = dir.join(name);
    let id = d.id.clone();
    mgr.add(d);
    id
}

#[tokio::test]
async fn a_dropped_local_file_is_copied_into_the_download_folder() {
    let src_dir = tempfile::tempdir().unwrap();
    let source = src_dir.path().join("report.pdf");
    let payload: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&source, &payload).unwrap();
    let out_dir = tempfile::tempdir().unwrap();

    let mgr = DownloadManager::new(Storage::open_memory().unwrap());
    let id = add(&mgr, out_dir.path(), &source, "report.pdf");

    let done = wait_done(&mgr, &id, Duration::from_secs(30)).await;
    assert_eq!(done.status, DownloadStatus::Completed, "{:?}", done.error);
    let dest = out_dir.path().join("report.pdf");
    assert_eq!(std::fs::read(&dest).unwrap(), payload, "imported bytes must match");
    assert_eq!(done.save_path, dest);
    assert_eq!(done.downloaded, payload.len() as u64);
    assert_eq!(done.total_size, Some(payload.len() as u64));
    assert!(source.is_file(), "the source is copied, never moved or deleted");

    let history = mgr.history(10, 0).expect("history readable");
    assert_eq!(history.len(), 1, "completion is recorded in the archive");
    assert_eq!(history[0].filename, "report.pdf");
    assert_eq!(history[0].url, done.url);
    assert_eq!(history[0].size, Some(payload.len() as u64));

    let leftovers: Vec<_> = std::fs::read_dir(out_dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n != "report.pdf")
        .collect();
    assert!(leftovers.is_empty(), "temporary files left behind: {leftovers:?}");
}

#[tokio::test]
async fn a_local_file_named_like_a_playlist_is_imported_verbatim() {
    let src_dir = tempfile::tempdir().unwrap();
    let source = src_dir.path().join("show.m3u8");
    let text = b"#EXTM3U\n#EXTINF:1,\nsegment.ts\n#EXT-X-ENDLIST\n";
    std::fs::write(&source, text).unwrap();
    let out_dir = tempfile::tempdir().unwrap();

    let mgr = DownloadManager::new(Storage::open_memory().unwrap());
    // `normalize_media` runs inside `add`; a local `.m3u8` must not be
    // dispatched to the HLS downloader (which would try to fetch it).
    let id = add(&mgr, out_dir.path(), &source, "show.m3u8");

    let done = wait_done(&mgr, &id, Duration::from_secs(30)).await;
    assert_eq!(done.status, DownloadStatus::Completed, "{:?}", done.error);
    assert_eq!(done.media, None);
    assert_eq!(std::fs::read(out_dir.path().join("show.m3u8")).unwrap(), text);
}

#[tokio::test]
async fn a_missing_local_file_fails_with_a_clear_error() {
    let out_dir = tempfile::tempdir().unwrap();
    let mgr = DownloadManager::new(Storage::open_memory().unwrap());
    let id = add(
        &mgr,
        out_dir.path(),
        &out_dir.path().join("does-not-exist.zip"),
        "does-not-exist.zip",
    );

    let done = wait_done(&mgr, &id, Duration::from_secs(30)).await;
    assert_eq!(done.status, DownloadStatus::Error);
    let error = done.error.unwrap_or_default();
    assert!(error.contains("could not read the local file"), "{error}");
    assert!(!out_dir.path().join("does-not-exist.zip").exists());
}
