//! Headless integration test for the download engine.
//!
//! Spins up a tiny in-process HTTP/1.1 server that supports `Range` requests
//! (and a second mode that refuses ranges to exercise the single-connection
//! fallback). Drives the real `DownloadManager` and asserts that the bytes
//! written to disk match the source and the final status is `Completed`.
//!
//! Run with: `cargo test -p dm-engine --test integration`

use dm_engine::manager::{DownloadEvent, DownloadManager};
use dm_engine::model::{Download, DownloadStatus, Settings};
use dm_engine::storage::Storage;
use dm_engine::task::layout_for_resume;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// 256 KiB of a deterministic, easily-verifiable pattern. The legacy
// tests use this — small enough to drain through the in-process
// server in a single TCP write and complete in well under a second.
fn payload() -> Vec<u8> {
    let mut v = Vec::with_capacity(256 * 1024);
    for i in 0..(256 * 1024) {
        v.push((i as u8).wrapping_mul(31).wrapping_add(7));
    }
    v
}

// 64 MiB variant for the persistence tests. With
// `connections_per_download = 8` the chunks are 8 MiB each, so a
// partial download always leaves work for the resumed manager AND
// the transfer takes long enough (>>100 ms) that the test's 20 ms
// `wait_for_min_bytes` poll reliably catches an in-progress state.
// 4 MiB was too small — the in-process server finishes the whole
// transfer in ~50 ms, faster than any reasonable poll.
fn large_payload() -> Vec<u8> {
    let mut v = Vec::with_capacity(64 * 1024 * 1024);
    for i in 0..(64 * 1024 * 1024) {
        v.push((i as u8).wrapping_mul(31).wrapping_add(7));
    }
    v
}

/// 0 = full Range support, 1 = claims no ranges (fallback path).
/// `size` selects between the 256 KiB and 4 MiB payloads; legacy
/// tests pass `0` (256 KiB), persistence tests pass `1` (4 MiB).
fn spawn_server(mode: u8, size: u8) -> u16 {
    let data = if size == 0 { payload() } else { large_payload() };
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind server");
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            if let Ok(mut s) = stream {
                let data = data.clone();
                std::thread::spawn(move || handle(&mut s, &data, mode));
            }
        }
    });
    port
}

fn handle(stream: &mut std::net::TcpStream, data: &[u8], mode: u8) {
    // Read headers only (we don't stream bodies back incrementally).
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if Instant::now() > deadline {
            return;
        }
        match stream.read(&mut byte) {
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
    let req = String::from_utf8_lossy(&buf);
    let mut lines = req.lines();
    let request_line = lines.next().unwrap_or("").to_string();
    let mut range: Option<(u64, u64)> = None;
    for line in lines {
        if let Some(rest) = line.to_ascii_lowercase().strip_prefix("range:") {
            range = parse_range(rest.trim(), data.len() as u64);
        }
    }

    let method = request_line
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string();

    // Mode 2: an anti-leech server. Every request WITHOUT a `Referer:`
    // header is answered with `403` + a tiny text/html stub, exactly the
    // shape bilibili's PCDN edge uses (and the shape the probe used to
    // misread as a successful probe: content-length 150, text/html,
    // no Accept-Ranges). With a referer it behaves like mode 0.
    if mode == 2 && !req.to_ascii_lowercase().contains("referer:") {
        let body = "<html>403 forbidden</html>";
        let resp = format!(
            "HTTP/1.1 403 Forbidden\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
        return;
    }

    // Mode 3: HEAD is rejected with 405 but ranged GETs work. The probe
    // must take the resource total from `Content-Range` of the 206 — the
    // 206's own `Content-Length` is the 1-byte probe range, and reading
    // it as the total planned a 1-byte "completed" download.
    if mode == 3 && method.eq_ignore_ascii_case("HEAD") {
        let body = "method not allowed";
        let resp = format!(
            "HTTP/1.1 405 Method Not Allowed\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
        return;
    }

    if method.eq_ignore_ascii_case("HEAD") {
        let body = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
            data.len()
        );
        let _ = stream.write_all(body.as_bytes());
        return;
    }

    if mode == 1 {
        // Refuse ranges: always serve the entire body as 200.
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nConnection: close\r\n\r\n",
            data.len()
        );
        let _ = stream.write_all(header.as_bytes());
        let _ = stream.write_all(data);
        let _ = stream.flush();
        return;
    }

    match range {
        Some((start, end)) => {
            let end = end.min((data.len() as u64) - 1);
            let slice = &data[start as usize..=end as usize];
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                start,
                end,
                data.len(),
                slice.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(slice);
            // Explicit `flush()` before the function returns.
            // Without it, the kernel buffer might not have
            // drained when the `stream` is dropped, and the
            // client (the chunk worker) could see a truncated
            // response. This is the root cause of the
            // `resume_after_crash` test failing at index
            // 8.4 MB with zeros: the server's 8 MB range
            // response was only ~400 KB by the time the
            // client read it. The fix is to flush the
            // response before the closure returns so the
            // kernel sends the full 8 MB.
            let _ = stream.flush();
        }
        None => {
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                data.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(data);
            let _ = stream.flush();
        }
    }
}

fn parse_range(spec: &str, total: u64) -> Option<(u64, u64)> {
    // Expects "bytes=START-END" (END optional or open-ended).
    let inner = spec.trim_start_matches("bytes=").trim();
    let mut it = inner.splitn(2, '-');
    let start = it.next()?.parse::<u64>().ok()?;
    let end = match it.next() {
        Some("") | None => total - 1,
        Some(e) => e.parse::<u64>().ok()?,
    };
    if start > end || end >= total {
        return None;
    }
    Some((start, end))
}

async fn wait_until_downloaded(mgr: &DownloadManager, id: &str) -> Download {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let d = mgr
            .get(id)
            .expect("download exists while waiting");
        if matches!(
            d.status,
            DownloadStatus::Completed | DownloadStatus::Error | DownloadStatus::Canceled
        ) {
            return d;
        }
        if Instant::now() > deadline {
            panic!("download {id} did not finish within 30s (status: {:?})", d.status);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn full_segmented_download_writes_correct_bytes() {
    let port = spawn_server(0, 0);
    let tmp = std::env::temp_dir().join(format!("dm_it_seg_{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&tmp);

    let storage = Storage::open_memory().expect("memory storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "seg".into();
    d.save_path = tmp.clone();
    let id = d.id.clone();
    mgr.add(d);

    let d = wait_until_downloaded(&mgr, &id).await;
    assert_eq!(
        d.status,
        DownloadStatus::Completed,
        "status was {:?}: {:?}",
        d.status,
        d.error
    );

    let written = std::fs::read(&tmp).expect("output file exists");
    assert_eq!(written.len(), payload().len(), "byte count matches");
    assert_eq!(written, payload(), "bytes match exactly");

    let _ = std::fs::remove_file(&tmp);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fallback_single_connection_when_no_ranges() {
    let port = spawn_server(1, 0);
    let tmp = std::env::temp_dir().join(format!("dm_it_fb_{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&tmp);

    let storage = Storage::open_memory().expect("memory storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "fb".into();
    d.save_path = tmp.clone();
    let id = d.id.clone();
    mgr.add(d);

    let d = wait_until_downloaded(&mgr, &id).await;
    assert_eq!(
        d.status,
        DownloadStatus::Completed,
        "fallback status was {:?}: {:?}",
        d.status,
        d.error
    );

    let written = std::fs::read(&tmp).expect("output file exists");
    assert_eq!(written, payload(), "fallback bytes match exactly");

    let _ = std::fs::remove_file(&tmp);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn checksum_mismatch_marks_error() {
    let port = spawn_server(0, 0);
    let tmp = std::env::temp_dir().join(format!("dm_it_chk_{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&tmp);

    let storage = Storage::open_memory().expect("memory storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "chk".into();
    d.save_path = tmp.clone();
    // Deliberately wrong checksum so verification must fail.
    d.checksum = Some(dm_engine::model::ChecksumSpec {
        algorithm: "sha256".to_string(),
        expected: "deadbeef".repeat(8),
    });
    let id = d.id.clone();
    mgr.add(d);

    let d = wait_until_downloaded(&mgr, &id).await;
    assert_eq!(
        d.status,
        DownloadStatus::Error,
        "expected checksum failure, got {:?}: {:?}",
        d.status,
        d.error
    );
    assert!(
        d.error
            .as_deref()
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains("checksum"),
        "error mentions checksum: {:?}",
        d.error
    );

    let _ = std::fs::remove_file(&tmp);
}

/// End-to-end: a download whose checksum matches the actual bytes must
/// complete for EVERY supported algorithm (md5 / sha1 / sha256 / sha512).
/// This pins the multi-algorithm support — the engine used to only
/// verify sha256 and silently skip every other algorithm name.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn checksum_match_completes_for_every_algorithm() {
    // Expected digests of the exact `payload()` the test server serves,
    // computed through the engine's own public digest helper.
    let payload = payload();
    let payload_file = std::env::temp_dir().join(format!("dm_it_chk_src_{}.bin", std::process::id()));
    std::fs::write(&payload_file, &payload).unwrap();
    let expected: &[(&str, String)] = &[
        ("md5", dm_engine::task::file_digest(&payload_file, dm_engine::model::ChecksumAlgorithm::Md5).unwrap()),
        ("sha1", dm_engine::task::file_digest(&payload_file, dm_engine::model::ChecksumAlgorithm::Sha1).unwrap()),
        ("sha256", dm_engine::task::file_digest(&payload_file, dm_engine::model::ChecksumAlgorithm::Sha256).unwrap()),
        ("sha512", dm_engine::task::file_digest(&payload_file, dm_engine::model::ChecksumAlgorithm::Sha512).unwrap()),
    ];
    let _ = std::fs::remove_file(&payload_file);

    for (algo, digest) in expected {
        let port = spawn_server(0, 0);
        let tmp = std::env::temp_dir().join(format!(
            "dm_it_chk_ok_{algo}_{}.bin",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);

        let storage = Storage::open_memory().expect("memory storage");
        let mgr = DownloadManager::with_settings(storage, Settings::default());

        let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
        d.id = format!("chk-ok-{algo}");
        d.save_path = tmp.clone();
        d.checksum = Some(dm_engine::model::ChecksumSpec {
            algorithm: algo.to_string(),
            expected: digest.clone(),
        });
        let id = d.id.clone();
        mgr.add(d);

        let d = wait_until_downloaded(&mgr, &id).await;
        assert_eq!(
            d.status,
            DownloadStatus::Completed,
            "{algo}: expected Completed, got {:?}: {:?}",
            d.status,
            d.error
        );
        // The file must have been promoted from `.part` to its final
        // name after the (passing) verification.
        assert!(tmp.exists(), "{algo}: final file exists after rename");

        let _ = std::fs::remove_file(&tmp);
    }
}

/// An algorithm the engine does not know must fail the download with a
/// clear message rather than silently skipping verification.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn checksum_unknown_algorithm_marks_error() {
    let port = spawn_server(0, 0);
    let tmp = std::env::temp_dir().join(format!("dm_it_chk_bad_{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&tmp);

    let storage = Storage::open_memory().expect("memory storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "chk-bad".into();
    d.save_path = tmp.clone();
    d.checksum = Some(dm_engine::model::ChecksumSpec {
        algorithm: "crc32".to_string(),
        expected: "00000000".to_string(),
    });
    let id = d.id.clone();
    mgr.add(d);

    let d = wait_until_downloaded(&mgr, &id).await;
    assert_eq!(d.status, DownloadStatus::Error, "unknown algorithm must error");
    let msg = d.error.as_deref().unwrap_or("");
    assert!(
        msg.contains("unsupported checksum algorithm"),
        "error should name the unsupported algorithm, got: {msg}"
    );

    let _ = std::fs::remove_file(&tmp);
}

// ── Persistence regression tests ────────────────────────────────────
//
// The original bug: `downloaded` and per-chunk `downloaded` were only
// flushed to SQLite on status transitions, so a hard kill mid-transfer
// lost every byte since the last status change. After the fix, the
// aggregator flushes the row every `PROGRESS_FLUSH_INTERVAL` (1 s) or
// every `PROGRESS_FLUSH_BYTES` (1 MiB), whichever fires first. These
// tests pin that contract end-to-end.

/// Wait until a download has at least `min_bytes` of in-memory progress
/// and then return its current `Download` snapshot. Used by the
/// crash-recovery tests to land the transfer at a known intermediate
/// state.
async fn wait_for_min_bytes(mgr: &DownloadManager, id: &str, min_bytes: u64) -> Download {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let d = mgr.get(id).expect("download exists while waiting");
        if d.downloaded >= min_bytes {
            return d;
        }
        if matches!(
            d.status,
            DownloadStatus::Completed | DownloadStatus::Error | DownloadStatus::Canceled
        ) {
            // Reached a terminal state before we hit the byte budget.
            return d;
        }
        if Instant::now() > deadline {
            panic!(
                "download {id} did not reach {min_bytes} bytes within 20s \
                 (last status: {:?}, downloaded: {})",
                d.status, d.downloaded
            );
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Regression test for the "starts at 7% instead of 30%" bug. Without
/// a periodic flush, the aggregator only persisted on status
/// transitions; a hard kill at 30% would leave the SQLite row at
/// `downloaded = 0`. With the fix, after a few hundred ms the row on
/// disk must already reflect a non-zero progress.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn progress_persists_to_sqlite_mid_transfer() {
    let port = spawn_server(0, 1);
    let tmp_dir = tempfile::tempdir().expect("tempdir");
    let db_path = tmp_dir.path().join("dm.sqlite");
    let out_path = tmp_dir.path().join("out.bin");
    let _ = std::fs::remove_file(&out_path);

    let storage = Storage::open(&db_path).expect("file storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "persist".into();
    d.save_path = out_path.clone();
    let id = d.id.clone();
    mgr.add(d);

    // Land the transfer at a known intermediate state. With a 4 MiB
    // payload and 8 chunk workers the transfer can finish in well
    // under 100 ms against the in-process server, so we may also
    // see `Completed` here — that's fine, the byte-equality with
    // the on-disk row is what matters.
    let snap = wait_for_min_bytes(&mgr, &id, 64 * 1024).await;
    assert!(
        snap.downloaded > 0,
        "test setup: download did not make progress"
    );
    assert!(
        matches!(
            snap.status,
            DownloadStatus::Downloading
                | DownloadStatus::Paused
                | DownloadStatus::Queued
                | DownloadStatus::Completed
        ),
        "expected an in-flight or just-completed state, got {:?}",
        snap.status
    );

    // Drop the manager (= simulate a hard kill). Note we do NOT call
    // cancel() — the row's on-disk status is whatever it was at the
    // last flush. We only assert that progress was flushed.
    drop(mgr);

    // Re-open a fresh manager + storage over the same file and
    // confirm the row survived.
    let storage2 = Storage::open(&db_path).expect("reopen storage");
    // Read by id, not via `load_active`: the transfer is allowed to have
    // finished by now, and a completed row is (correctly) not "active".
    // What this test checks is that the progress *was flushed*, whatever
    // the final status is.
    let row = storage2
        .load_download("persist")
        .expect("load_download")
        .expect("the row must survive a restart");
    assert_eq!(row.id, "persist");
    assert!(
        row.downloaded > 0,
        "downloaded was 0 after restart — periodic flush is broken \
         (snap.downloaded = {}, snap.status = {:?})",
        snap.downloaded,
        snap.status
    );
    // Per-chunk downloaded must also have been persisted so the
    // resume range can be reconstructed.
    let total_chunk_downloaded: u64 = row.chunks.iter().map(|c| c.downloaded).sum();
    assert_eq!(
        total_chunk_downloaded, row.downloaded,
        "per-chunk downloaded ({}) must sum to total downloaded ({})",
        total_chunk_downloaded, row.downloaded
    );
    assert!(
        row.chunks.iter().any(|c| c.downloaded > 0),
        "no chunk has any downloaded bytes — resume would re-download from 0"
    );
}

/// End-to-end crash recovery: a hard kill leaves a row that still says
/// `downloading`, a chunk layout, and a `.part` holding some of the
/// bytes. A fresh manager over the same DB must resume from there and
/// finish with exactly the source bytes.
///
/// The crashed state is **seeded by hand** rather than produced by
/// dropping a live manager. Dropping a manager does not stop its Tokio
/// task, so the previous version of this test kept downloading in the
/// background: on a fast loopback the row was often already `Completed`
/// (or the old task was still writing the same `.part` as the new one)
/// by the time the restart looked at it. Seeding is what makes the
/// assertion about *resume*, not about who won a race.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_after_crash_finishes_with_correct_bytes() {
    let port = spawn_server(0, 1);
    let tmp_dir = tempfile::tempdir().expect("tempdir");
    let db_path = tmp_dir.path().join("dm.sqlite");
    let out_path = tmp_dir.path().join("out.bin");
    let payload = large_payload();
    let total = payload.len() as u64;
    let already_have = 1024 * 1024u64;

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "crash".into();
    d.save_path = out_path.clone();
    d.total_size = Some(total);
    d.can_resume = true;
    d.status = DownloadStatus::Downloading;
    let mut chunks = layout_for_resume(total, 8);
    assert!(chunks[0].end - chunks[0].start + 1 > already_have);
    chunks[0].downloaded = already_have;
    d.downloaded = already_have;
    d.chunks = chunks;

    // What the OS would have flushed before the power went out.
    std::fs::write(d.part_path(), &payload[..already_have as usize]).expect("seed .part");
    {
        let storage = Storage::open(&db_path).expect("file storage");
        storage.save_download(&d).expect("seed row");
    }

    let storage = Storage::open(&db_path).expect("reopen storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());
    mgr.start().await;

    let d = wait_until_downloaded(&mgr, "crash").await;
    assert_eq!(
        d.status,
        DownloadStatus::Completed,
        "resumed download did not complete: status={:?} err={:?}",
        d.status,
        d.error
    );
    assert!(
        d.downloaded >= already_have,
        "progress was thrown away: {} < {already_have}",
        d.downloaded
    );

    let written = std::fs::read(&out_path).expect("output file exists");
    assert_eq!(
        written.len(),
        payload.len(),
        "resumed file length does not match server"
    );
    assert_eq!(written, payload, "resumed file bytes do not match the source payload");
}

/// Resume with a *middle* chunk partially written. The fully-covered
/// chunks must be skipped (a malformed `bytes=N-N-1` range would be
/// rejected by the server and corrupt/restart the transfer), the partial
/// chunk must continue from its saved offset, and the output must be
/// byte-identical to the source.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_with_a_partially_completed_middle_chunk_skips_covered_work() {
    let port = spawn_server(0, 1);
    let tmp_dir = tempfile::tempdir().expect("tempdir");
    let out_path = tmp_dir.path().join("out.bin");
    let payload = large_payload();
    let total = payload.len() as u64;

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "middle".into();
    d.save_path = out_path.clone();
    d.total_size = Some(total);
    d.can_resume = true;
    d.status = DownloadStatus::Downloading;
    let mut chunks = layout_for_resume(total, 8);
    assert!(
        chunks.len() >= 4,
        "expected a multi-chunk layout, got {}",
        chunks.len()
    );
    let covered_first_two = chunks[1].end + 1;
    let chunk_len = chunks[2].end - chunks[2].start + 1;
    let partial = chunk_len / 3;
    assert!(partial > 0 && partial < chunk_len);
    chunks[0].downloaded = chunks[0].end - chunks[0].start + 1;
    chunks[1].downloaded = chunks[1].end - chunks[1].start + 1;
    chunks[2].downloaded = partial;
    let on_disk = covered_first_two + partial;
    assert_eq!(on_disk, chunks[2].start + partial);
    d.downloaded = on_disk;
    d.chunks = chunks;
    std::fs::write(d.part_path(), &payload[..on_disk as usize]).expect("seed .part");

    let storage = Storage::open_memory().expect("memory storage");
    storage.save_download(&d).expect("seed row");
    let mgr = DownloadManager::with_settings(storage, Settings::default());
    mgr.start().await;

    let done = wait_until_downloaded(&mgr, "middle").await;
    assert_eq!(
        done.status,
        DownloadStatus::Completed,
        "resumed download did not complete: status={:?} err={:?}",
        done.status,
        done.error
    );
    let written = std::fs::read(&out_path).expect("output file exists");
    assert_eq!(written.len(), payload.len());
    assert_eq!(written, payload, "middle-chunk resume wrote wrong bytes");
}

/// Cancellation must persist whatever progress was made. The
/// aggregator's final flush guarantees that even if the user hits
/// Cancel the instant the transfer starts, the row records the
/// partial work instead of snapping back to 0.
///
/// The download is speed-capped on purpose: at loopback speed the 64 MiB
/// payload can finish between `wait_for_min_bytes` and `cancel()`, which
/// made this test flaky — it asserted `Canceled` on a row that had
/// legitimately completed first. The cap keeps the transfer alive long
/// enough for the cancel to be the thing that ends it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_persists_partial_progress() {
    let port = spawn_server(0, 1);
    let tmp_dir = tempfile::tempdir().expect("tempdir");
    let db_path = tmp_dir.path().join("dm.sqlite");
    let out_path = tmp_dir.path().join("out.bin");

    let storage = Storage::open(&db_path).expect("file storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "cancel".into();
    d.save_path = out_path.clone();
    // 512 KiB/s against a 64 MiB payload: minutes of headroom.
    d.speed_limit = Some(512 * 1024);
    let id = d.id.clone();
    mgr.add(d);

    let snap = wait_for_min_bytes(&mgr, &id, 32 * 1024).await;
    assert_eq!(
        snap.status,
        DownloadStatus::Downloading,
        "the speed cap should have kept the transfer running"
    );
    let partial = snap.downloaded;
    mgr.cancel(&id);

    // Wait for the task to finalize before reopening the database, or
    // the assertion races the very flush it is meant to check.
    let canceled = wait_until_downloaded(&mgr, &id).await;
    assert_eq!(canceled.status, DownloadStatus::Canceled);
    drop(mgr);

    let storage2 = Storage::open(&db_path).expect("reopen storage");
    let row = storage2
        .load_download("cancel")
        .expect("load_download")
        .expect("cancel row should still exist (status = canceled)");
    assert_eq!(row.status, DownloadStatus::Canceled);
    // `>=`, not `==`. The guarantee is "no progress is lost", and the
    // value on disk is written from the *current* in-memory count when
    // the task finalizes — so the row can legitimately hold more than
    // the snapshot taken a moment earlier. A value *below* the snapshot
    // means work was rolled back, which is the bug this test guards.
    assert!(
        row.downloaded >= partial,
        "cancel must not discard progress: observed {partial} in-memory, \
         but only {} on disk — a value below the snapshot means work was \
         rolled back",
        row.downloaded
    );
}

/// Every `DownloadEvent` carries the id it is about; `Removed` carries
/// only the id.
fn event_id(e: &DownloadEvent) -> Option<&str> {
    match e {
        DownloadEvent::Added(d)
        | DownloadEvent::Progress(d)
        | DownloadEvent::StatusChanged(d)
        | DownloadEvent::Completed(d)
        | DownloadEvent::Error(d) => Some(&d.id),
        DownloadEvent::Removed(id) => Some(id),
    }
}

/// Regression test for the "canceled ghost" bug: remove a *running*
/// download and it refuses to go away.
///
/// Sequence before the fix:
///   1. `remove()` drops the task, deletes the SQLite row, emits `Removed`.
///   2. The in-flight chunk worker only notices the cancel flag when it
///      next polls, then runs `run_download`'s finalize path, which
///      `save_download`s the row — an UPSERT, so the deleted row is
///      re-created (and comes back on the next launch) — and emits
///      `StatusChanged(Canceled)`.
///   3. The frontend had already dropped the row from `Removed`, so the
///      `StatusChanged` re-inserts it. The ghost then survived until
///      something triggered a full list refresh, which is why clicking
///      Resume appeared to dismiss it.
///
/// `DownloadControl::remove()` + the finalize/flush guards make step 2
/// a no-op. The existing lib test `remove_does_not_emit_canceled_status_change`
/// never started the download, so there was no worker to reproduce it —
/// this test is the one that actually removes a task mid-transfer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn remove_while_downloading_leaves_no_ghost_row() {
    // `size = 1` gives the 64 MiB payload, so the transfer is reliably
    // still in flight when we remove it.
    let port = spawn_server(0, 1);
    let tmp_dir = tempfile::tempdir().expect("tempdir");
    let db_path = tmp_dir.path().join("dm.sqlite");
    let out_path = tmp_dir.path().join("ghost.bin");

    let storage = Storage::open(&db_path).expect("file storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let events: Arc<Mutex<Vec<DownloadEvent>>> = Arc::new(Mutex::new(Vec::new()));
    {
        let events = events.clone();
        mgr.set_event_sink(Arc::new(move |e| events.lock().unwrap().push(e)));
    }

    let mut d = Download::new(format!("http://127.0.0.1:{port}/ghost.bin"));
    d.id = "ghost".into();
    d.save_path = out_path.clone();
    mgr.add(d);

    wait_for_min_bytes(&mgr, "ghost", 1024 * 1024).await;
    mgr.remove("ghost");

    // Let the worker notice the flag and reach its finalize path — the
    // step that used to resurrect the row.
    tokio::time::sleep(Duration::from_millis(500)).await;

    assert!(
        mgr.get("ghost").is_none(),
        "the in-memory entry must stay gone after remove()"
    );

    let recorded = events.lock().unwrap().clone();
    let removed_at = recorded
        .iter()
        .rposition(|e| matches!(e, DownloadEvent::Removed(id) if id == "ghost"))
        .expect("remove() must emit Removed");
    let after_removed: Vec<&DownloadEvent> = recorded
        .iter()
        .skip(removed_at + 1)
        .filter(|e| event_id(e) == Some("ghost"))
        .collect();
    assert!(
        after_removed.is_empty(),
        "nothing may be emitted for a removed download after its Removed \
         event; got {after_removed:?}"
    );

    drop(mgr);

    // The half that survives a restart: the row must not be back in
    // SQLite.
    let storage2 = Storage::open(&db_path).expect("reopen storage");
    let resurrected: Vec<Download> = storage2
        .load_active()
        .expect("load_active")
        .into_iter()
        .filter(|d| d.id == "ghost")
        .collect();
    assert!(
        resurrected.is_empty(),
        "the worker's finalize path must not re-insert a removed row, found {resurrected:?}"
    );
}

// ── Anti-leech probe regressions ────────────────────────────────────
//
// Reported with a real bilibili PCDN URL: the grab produced a
// "Completed" download of exactly 150 B whose content was the head of
// the real stream. The chain: the probe sent no per-download Referer,
// the CDN answered `403 + text/html + Content-Length: 150`, and the
// probe consumed that error page's headers as a successful probe —
// total_size = 150, one chunk. The chunk worker (which *did* carry the
// Referer) then requested `Range: bytes=0-149`, got 206 with the first
// 150 real bytes, and the task renamed it done. These tests pin both
// halves of the fix: the probe must carry the download's credentials,
// and a non-success probe response must fail the download instead of
// describing it.

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn anti_leech_probe_succeeds_with_per_download_referer() {
    let port = spawn_server(2, 0);
    let tmp = std::env::temp_dir().join(format!("dm_it_leech_ok_{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&tmp);

    let storage = Storage::open_memory().expect("memory storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/video.m4s"));
    d.id = "leech-ok".into();
    d.save_path = tmp.clone();
    // The capture dialog pre-fills these from the browser for
    // browser-grabbed URLs; they must reach the PROBE, not just the
    // chunk workers.
    d.headers.insert("Referer".into(), "https://www.bilibili.com/".into());
    let id = d.id.clone();
    mgr.add(d);

    let d = wait_until_downloaded(&mgr, &id).await;
    assert_eq!(
        d.status,
        DownloadStatus::Completed,
        "status was {:?}: {:?}",
        d.status,
        d.error
    );
    // The old bug planned total = the 403 stub's Content-Length (150)
    // and "completed" after one tiny ranged slice.
    assert_eq!(
        d.total_size,
        Some(payload().len() as u64),
        "total must be the real resource size, got {:?}",
        d.total_size
    );
    let written = std::fs::read(&tmp).expect("output file exists");
    assert_eq!(written, payload(), "bytes match exactly");

    let _ = std::fs::remove_file(&tmp);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn anti_leech_probe_without_credentials_fails_loudly() {
    let port = spawn_server(2, 0);
    let tmp = std::env::temp_dir().join(format!("dm_it_leech_no_{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&tmp);

    let storage = Storage::open_memory().expect("memory storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/video.m4s"));
    d.id = "leech-no".into();
    d.save_path = tmp.clone();
    let id = d.id.clone();
    mgr.add(d);

    let d = wait_until_downloaded(&mgr, &id).await;
    // The download must NOT "complete" with the error page. It fails —
    // loudly, with the real HTTP status — instead.
    assert_eq!(
        d.status,
        DownloadStatus::Error,
        "a 403 on every request must surface as an error, got {:?} ({:?})",
        d.status,
        d.error
    );
    let err = d.error.unwrap_or_default();
    assert!(err.contains("403"), "error should name the status: {err:?}");
    assert!(
        !tmp.exists(),
        "the final file must never be created for a refused download"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn probe_total_prefers_content_range_on_206() {
    let port = spawn_server(3, 0);
    let tmp = std::env::temp_dir().join(format!("dm_it_cr_{}.bin", std::process::id()));
    let _ = std::fs::remove_file(&tmp);

    let storage = Storage::open_memory().expect("memory storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "cr".into();
    d.save_path = tmp.clone();
    let id = d.id.clone();
    mgr.add(d);

    let d = wait_until_downloaded(&mgr, &id).await;
    assert_eq!(
        d.status,
        DownloadStatus::Completed,
        "status was {:?}: {:?}",
        d.status,
        d.error
    );
    // HEAD was rejected; the ranged 0-0 probe answered
    // `Content-Length: 1` + `Content-Range: bytes 0-0/{N}`. The total
    // must come from Content-Range — Content-Length of a 206 is the
    // partial size, and reading it as the total planned a 1-byte
    // "completed" download.
    assert_eq!(
        d.total_size,
        Some(payload().len() as u64),
        "total must come from Content-Range, got {:?}",
        d.total_size
    );
    let written = std::fs::read(&tmp).expect("output file exists");
    assert_eq!(written, payload(), "bytes match exactly");

    let _ = std::fs::remove_file(&tmp);
}

// ── Startup self-heal + resume guard ────────────────────────────────
//
// Real-world report: a COMPLETED (merged) task became "Queued at 0 %"
// after an app restart while the file sat intact on disk. Chain: the
// row was resumed/resumed-again after completion (re-downloading its
// original part URL, which 403'd), persisted as `error` with
// downloaded = 0, and on restart the error row loaded as active →
// `Queued` + verify reset the progress. Two fixes, both pinned here:
// `resume()` must ignore completed rows, and `start()` must restore a
// row whose final file is already complete on disk.

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn startup_self_heals_a_complete_file_marked_error() {
    let port = spawn_server(0, 0);
    let tmp = std::env::temp_dir().join(format!("dm_it_heal_{}.bin", std::process::id()));
    // The "intact file": full payload already on disk.
    std::fs::write(&tmp, payload()).expect("write intact file");

    let storage = Storage::open_memory().expect("memory storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    // The row as it would be persisted after the crash/re-download
    // mess: status error, progress zeroed, but the file is complete.
    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "heal".into();
    d.save_path = tmp.clone();
    d.total_size = Some(payload().len() as u64);
    d.downloaded = 0;
    d.chunks = vec![dm_engine::model::ChunkState {
        index: 0,
        start: 0,
        end: payload().len() as u64 - 1,
        downloaded: 0,
    }];
    d.status = DownloadStatus::Error;
    d.error = Some("http error: 403".into());
    let id = d.id.clone();
    // `add` persists the row as-is (error rows are not spawned).
    mgr.add(d);
    mgr.start().await;

    let d = mgr.get(&id).expect("row exists");
    assert_eq!(
        d.status,
        DownloadStatus::Completed,
        "an intact final file must self-heal to Completed, got {:?} ({:?})",
        d.status,
        d.error
    );
    assert_eq!(d.downloaded, payload().len() as u64);
    let written = std::fs::read(&tmp).expect("file still on disk");
    assert_eq!(written, payload(), "the intact file is untouched");

    let _ = std::fs::remove_file(&tmp);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_on_a_completed_row_is_a_no_op() {
    let port = spawn_server(0, 0);
    let tmp = std::env::temp_dir().join(format!("dm_it_res_{}.bin", std::process::id()));
    std::fs::write(&tmp, payload()).expect("write file");

    let storage = Storage::open_memory().expect("memory storage");
    let mgr = DownloadManager::with_settings(storage, Settings::default());

    let mut d = Download::new(format!("http://127.0.0.1:{port}/file.bin"));
    d.id = "res".into();
    d.save_path = tmp.clone();
    d.total_size = Some(payload().len() as u64);
    d.downloaded = payload().len() as u64;
    d.status = DownloadStatus::Completed;
    let id = d.id.clone();
    mgr.add(d);

    // Resuming a completed row used to re-download the row's ORIGINAL
    // url — for a merged pair row that overwrote the merged file.
    mgr.resume(&id);
    let d = mgr.get(&id).expect("row exists");
    assert_eq!(d.status, DownloadStatus::Completed);
    assert_eq!(d.downloaded, payload().len() as u64);
    let written = std::fs::read(&tmp).expect("merged file intact");
    assert_eq!(written, payload(), "the file must not be touched");

    let _ = std::fs::remove_file(&tmp);
}
