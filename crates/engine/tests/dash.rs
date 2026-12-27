//! DASH end-to-end: a `.mpd` grab must produce media, not the XML.
//!
//! These tests drive the real `DownloadManager` against a local HTTP
//! server. The pure parsing rules live in `src/dash.rs`; here we check
//! that the engine expands a manifest, concatenates its segments, merges
//! a video+audio pair, and refuses DRM.

use dm_engine::manager::DownloadManager;
use dm_engine::model::{Download, DownloadStatus};
use dm_engine::storage::Storage;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Asset {
    content_type: &'static str,
    body: Vec<u8>,
}

/// Serve `assets` on an ephemeral port. `Range: bytes=a-b` is honoured
/// with a `206`, which is what a `SegmentList` over one file needs.
fn serve(assets: HashMap<String, Asset>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port();
    let assets = Arc::new(assets);
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&requests);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { break };
            let assets = assets.clone();
            let seen = Arc::clone(&seen);
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let mut byte = [0u8; 1];
                let deadline = Instant::now() + Duration::from_secs(5);
                while Instant::now() < deadline {
                    match socket.read(&mut byte) {
                        Ok(0) => break,
                        Ok(_) => {
                            buf.push(byte[0]);
                            if buf.ends_with(b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => return,
                    }
                }
                let request = String::from_utf8_lossy(&buf).to_string();
                let mut lines = request.lines();
                let path = lines
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .to_string();
                seen.lock().unwrap().push(path.clone());
                let range = lines
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.eq_ignore_ascii_case("range") {
                            Some(value.trim().to_string())
                        } else {
                            None
                        }
                    })
                    .and_then(|value| {
                        let spec = value.strip_prefix("bytes=")?;
                        let (start, end) = spec.split_once('-')?;
                        Some((start.parse::<usize>().ok()?, end.parse::<usize>().ok()?))
                    });

                let response = match assets.get(&path) {
                    Some(asset) => {
                        let total = asset.body.len();
                        match range {
                            Some((start, end)) => {
                                let end = end.min(total.saturating_sub(1));
                                if start > end || start >= total {
                                    (
                                        416,
                                        "application/octet-stream",
                                        Vec::new(),
                                        Some(format!("bytes */{total}")),
                                    )
                                } else {
                                    let body = asset.body[start..=end].to_vec();
                                    (
                                        206,
                                        asset.content_type,
                                        body,
                                        Some(format!("bytes {start}-{end}/{total}")),
                                    )
                                }
                            }
                            None => (200, asset.content_type, asset.body.clone(), None),
                        }
                    }
                    None => (404, "text/plain", b"not found".to_vec(), None),
                };
                let (status, content_type, body, content_range) = response;
                let extra = content_range
                    .map(|r| format!("Content-Range: {r}\r\n"))
                    .unwrap_or_default();
                let head = format!(
                    "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    if status == 206 { "Partial Content" } else { "OK" },
                    body.len()
                );
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(&body);
            });
        }
    });
    (port, requests)
}

fn manifest(body: impl AsRef<str>) -> Asset {
    Asset {
        content_type: "application/dash+xml",
        body: body.as_ref().as_bytes().to_vec(),
    }
}

fn bytes_asset(body: Vec<u8>) -> Asset {
    Asset {
        content_type: "video/iso.segment",
        body,
    }
}

fn add(mgr: &DownloadManager, dir: &Path, url: String, name: &str) -> String {
    let mut d = Download::new(url);
    d.filename = name.to_string();
    d.save_path = dir.join(name);
    let id = d.id.clone();
    mgr.add(d);
    id
}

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

fn concat(parts: &[Vec<u8>]) -> Vec<u8> {
    parts.iter().flat_map(|p| p.iter().copied()).collect()
}

#[tokio::test]
async fn a_dash_template_downloads_segments_in_order_and_names_the_mp4() {
    let init = b"INIT-BYTES".to_vec();
    let seg1 = b"SEG-ONE".to_vec();
    let seg2 = b"SEG-TWO".to_vec();

    let mpd = r#"<?xml version="1.0"?>
<MPD type="static" mediaPresentationDuration="PT4S">
  <Period duration="PT4S">
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1" duration="2" startNumber="1"
                       initialization="init.m4s" media="seg-$Number$.m4s"/>
      <Representation id="v" bandwidth="1000" width="128" height="72"/>
    </AdaptationSet>
  </Period>
</MPD>"#;
    let mut assets = HashMap::new();
    assets.insert("/movie.mpd".to_string(), manifest(mpd));
    assets.insert("/init.m4s".to_string(), bytes_asset(init.clone()));
    assets.insert("/seg-1.m4s".to_string(), bytes_asset(seg1.clone()));
    assets.insert("/seg-2.m4s".to_string(), bytes_asset(seg2.clone()));
    let (port, _requests) = serve(assets);

    let dir = tempfile::tempdir().unwrap();
    let mgr = DownloadManager::new(Storage::open_memory().unwrap());
    let id = add(
        &mgr,
        dir.path(),
        format!("http://127.0.0.1:{port}/movie.mpd"),
        "movie.mpd",
    );

    let done = wait_done(&mgr, &id, Duration::from_secs(30)).await;
    assert_eq!(done.status, DownloadStatus::Completed, "{:?}", done.error);
    assert_eq!(done.filename, "movie.mp4", "the row names the media, not the manifest");
    let out = std::fs::read(dir.path().join("movie.mp4")).expect("movie.mp4");
    assert_eq!(out, concat(&[init, seg1, seg2]));
    assert_eq!(done.downloaded, out.len() as u64);
    assert!(!String::from_utf8_lossy(&out).starts_with("<?xml"));
}

#[tokio::test]
async fn a_dash_segment_list_honours_byte_ranges() {
    let payload: Vec<u8> = (0..300u32).map(|i| (i % 251) as u8).collect();
    let mpd = r#"<MPD mediaPresentationDuration="PT4S">
  <Period>
    <AdaptationSet mimeType="video/mp4">
      <Representation id="v" bandwidth="1000">
        <BaseURL>one.mp4</BaseURL>
        <SegmentList timescale="1" duration="2">
          <Initialization range="0-49"/>
          <SegmentURL mediaRange="50-149"/>
          <SegmentURL mediaRange="150-299"/>
        </SegmentList>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>"#;
    let mut assets = HashMap::new();
    assets.insert("/one.mpd".to_string(), manifest(mpd));
    assets.insert("/one.mp4".to_string(), bytes_asset(payload.clone()));
    let (port, _requests) = serve(assets);

    let dir = tempfile::tempdir().unwrap();
    let mgr = DownloadManager::new(Storage::open_memory().unwrap());
    let id = add(
        &mgr,
        dir.path(),
        format!("http://127.0.0.1:{port}/one.mpd"),
        "one.mpd",
    );

    let done = wait_done(&mgr, &id, Duration::from_secs(30)).await;
    assert_eq!(done.status, DownloadStatus::Completed, "{:?}", done.error);
    let out = std::fs::read(dir.path().join("one.mp4")).expect("one.mp4");
    assert_eq!(out, payload, "init + the two ranged slices, in order");
}

#[tokio::test]
async fn a_drm_manifest_is_refused_before_any_segment_is_fetched() {
    let mpd = r#"<MPD mediaPresentationDuration="PT2S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <ContentProtection schemeIdUri="urn:mpeg:dash:mp4protection:2011" value="cenc"/>
      <SegmentTemplate timescale="1" duration="2" media="seg-$Number$.m4s"/>
      <Representation id="v" bandwidth="1000"/>
    </AdaptationSet>
  </Period>
</MPD>"#;
    let mut assets = HashMap::new();
    assets.insert("/drm.mpd".to_string(), manifest(mpd));
    assets.insert("/seg-1.m4s".to_string(), bytes_asset(b"x".to_vec()));
    let (port, requests) = serve(assets);

    let dir = tempfile::tempdir().unwrap();
    let mgr = DownloadManager::new(Storage::open_memory().unwrap());
    let id = add(
        &mgr,
        dir.path(),
        format!("http://127.0.0.1:{port}/drm.mpd"),
        "drm.mpd",
    );

    let done = wait_done(&mgr, &id, Duration::from_secs(30)).await;
    assert_eq!(done.status, DownloadStatus::Error);
    let error = done.error.unwrap_or_default();
    assert!(error.contains("DRM-protected"), "{error}");
    assert!(requests
        .lock()
        .unwrap()
        .iter()
        .all(|p| p == "/drm.mpd"));
    assert!(!dir.path().join("drm.mp4").exists());
}

/// Generate real DASH output with ffmpeg, then let DM expand and merge it.
#[tokio::test]
async fn a_dash_video_and_audio_pair_is_merged_into_one_playable_file() {
    if dm_engine::media::which("ffmpeg").is_none() || dm_engine::media::which("ffprobe").is_none() {
        eprintln!("skipping: ffmpeg/ffprobe is not installed");
        return;
    }
    let gen = tempfile::tempdir().unwrap();
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=3:size=128x72:rate=5",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=3",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "64k",
            "-f",
            "dash",
            "-seg_duration",
            "1",
            "-use_template",
            "1",
            "-use_timeline",
            "1",
            "-init_seg_name",
            "init-$RepresentationID$.m4s",
            "-media_seg_name",
            "chunk-$RepresentationID$-$Number%05d$.m4s",
        ])
        .arg(gen.path().join("out.mpd"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("spawn ffmpeg");
    assert!(status.success(), "could not synthesise a DASH stream");

    let mut assets = HashMap::new();
    for entry in std::fs::read_dir(gen.path()).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().to_string();
        let body = std::fs::read(entry.path()).unwrap();
        let content_type = if name.ends_with(".mpd") {
            "application/dash+xml"
        } else if name.starts_with("init") {
            "video/iso.segment"
        } else {
            "video/iso.segment"
        };
        assets.insert(format!("/{name}"), Asset { content_type, body });
    }
    let (port, _requests) = serve(assets);

    let out_dir = tempfile::tempdir().unwrap();
    let mgr = DownloadManager::new(Storage::open_memory().unwrap());
    let id = add(
        &mgr,
        out_dir.path(),
        format!("http://127.0.0.1:{port}/out.mpd"),
        "out.mpd",
    );

    let done = wait_done(&mgr, &id, Duration::from_secs(120)).await;
    assert_eq!(done.status, DownloadStatus::Completed, "{:?}", done.error);
    let out = std::path::PathBuf::from(&done.save_path);
    assert_eq!(done.filename, "out.mp4");
    assert!(out.is_file(), "merged file missing: {}", out.display());
    let streams = dm_engine::media::probe_stream_counts(&out)
        .await
        .expect("ffprobe on the merged file");
    assert_eq!(streams.0, 1, "exactly one video stream, got {streams:?}");
    assert_eq!(streams.1, 1, "exactly one audio stream, got {streams:?}");
    // The per-track temporary parts are cleaned up after the merge.
    let leftovers: Vec<_> = std::fs::read_dir(out_dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n != "out.mp4")
        .collect();
    assert!(leftovers.is_empty(), "temporary files left behind: {leftovers:?}");
}
