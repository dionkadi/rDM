//! Optional scale test: a multi-GiB download in parallel chunks.
//!
//! Ignored by default because the default size is 10 GiB and the file is
//! written to disk (the point is to exercise chunk planning, per-chunk
//! Range requests, progress aggregation and finalize at a size ordinary
//! tests never reach). Run it explicitly:
//!
//! ```text
//! cargo test -p dm-engine --test large_download -- --ignored --nocapture
//! ```
//!
//! Environment overrides:
//! * `DM_LARGE_DOWNLOAD_BYTES` — size in bytes (default 10 GiB); use a
//!   smaller value for a quick smoke run of the same code path.
//! * `DM_LARGE_DOWNLOAD_DIR` — parent directory for the scratch file
//!   (default the OS temp dir); point it at a filesystem with room.

use dm_engine::manager::DownloadManager;
use dm_engine::model::{Download, DownloadStatus, Settings};
use dm_engine::storage::Storage;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

const DEFAULT_BYTES: u64 = 10 * 1024 * 1024 * 1024;
const BLOCK: usize = 64 * 1024;

/// Deterministic payload byte at an absolute offset.
fn pattern_at(offset: u64) -> u8 {
    ((offset % 251) as u8).wrapping_mul(31).wrapping_add(7)
}

/// Minimal HTTP/1.1 origin that knows the total length, accepts Range
/// requests and streams bytes on the fly (never allocates the file).
fn serve(total: u64) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { break };
            std::thread::spawn(move || handle(&mut s, total));
        }
    });
    port
}

fn handle(s: &mut std::net::TcpStream, total: u64) {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        match s.read(&mut byte) {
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
    let method = req
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().next())
        .unwrap_or("");
    let mut range: Option<(u64, u64)> = None;
    for line in req.lines() {
        if let Some(rest) = line.to_ascii_lowercase().strip_prefix("range:") {
            let spec = rest.trim().trim_start_matches("bytes=");
            if let Some((a, b)) = spec.split_once('-') {
                let start = a.trim().parse::<u64>().unwrap_or(0);
                let end = if b.trim().is_empty() {
                    total.saturating_sub(1)
                } else {
                    b.trim().parse::<u64>().unwrap_or(total.saturating_sub(1))
                };
                range = Some((start, end.min(total.saturating_sub(1))));
            }
        }
    }

    if method.eq_ignore_ascii_case("HEAD") {
        let _ = write!(
            s,
            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n"
        );
        return;
    }

    let (status, start, end, ranged) = match range {
        Some((a, b)) if a <= b && a < total => ("206 Partial Content", a, b, true),
        Some(_) => {
            let body = b"Range Not Satisfiable";
            let _ = write!(
                s,
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Type: text/plain\r\nContent-Range: bytes */{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(body);
            return;
        }
        None => ("200 OK", 0, total.saturating_sub(1), false),
    };
    if ranged {
        let _ = write!(
            s,
            "HTTP/1.1 {status}\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
            end - start + 1
        );
    } else {
        let _ = write!(
            s,
            "HTTP/1.1 {status}\r\nContent-Length: {total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n"
        );
    }

    let mut pos = start;
    let mut block = vec![0u8; BLOCK];
    while pos <= end {
        let n = ((end - pos + 1).min(BLOCK as u64)) as usize;
        for (i, slot) in block[..n].iter_mut().enumerate() {
            *slot = pattern_at(pos + i as u64);
        }
        if s.write_all(&block[..n]).is_err() {
            return;
        }
        pos += n as u64;
    }
    let _ = s.flush();
}

fn check_offset(file: &mut std::fs::File, offset: u64) {
    file.seek(SeekFrom::Start(offset)).expect("seek sample");
    let mut sample = vec![0u8; 4096];
    file.read_exact(&mut sample).expect("read sample");
    for (i, byte) in sample.iter().enumerate() {
        let at = offset + i as u64;
        assert_eq!(*byte, pattern_at(at), "byte mismatch at offset {at}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "slow: downloads 10 GiB by default; run explicitly or set DM_LARGE_DOWNLOAD_BYTES"]
async fn a_ten_gib_download_in_chunks_matches_the_source() {
    let total = std::env::var("DM_LARGE_DOWNLOAD_BYTES")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_BYTES);
    let out_dir = match std::env::var("DM_LARGE_DOWNLOAD_DIR") {
        Ok(dir) => tempfile::tempdir_in(dir).expect("temp dir in DM_LARGE_DOWNLOAD_DIR"),
        Err(_) => tempfile::tempdir().expect("temp dir"),
    };
    let out_path = out_dir.path().join("large.bin");
    let port = serve(total);

    let mut settings = Settings::default();
    settings.connections_per_download = 4;
    settings.max_concurrent_downloads = 1;
    let mgr = DownloadManager::with_settings(Storage::open_memory().expect("memory storage"), settings);
    let mut d = Download::new(format!("http://127.0.0.1:{port}/large.bin"));
    d.id = "large".into();
    d.filename = "large.bin".into();
    d.save_path = out_path.clone();
    let id = d.id.clone();
    mgr.add(d);

    let started = Instant::now();
    let deadline = started + Duration::from_secs(60 * 60);
    let done = loop {
        let d = mgr.get(&id).expect("row exists");
        if matches!(
            d.status,
            DownloadStatus::Completed | DownloadStatus::Error | DownloadStatus::Canceled
        ) {
            break d;
        }
        assert!(Instant::now() < deadline, "large download timed out: {d:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let elapsed = started.elapsed();
    assert_eq!(done.status, DownloadStatus::Completed, "{:?}", done.error);
    assert_eq!(done.total_size, Some(total));
    assert_eq!(done.downloaded, total);
    assert!(
        done.chunks.len() >= 2,
        "the range-capable origin should have been split into chunks, got {:?}",
        done.chunks.len()
    );

    let meta = std::fs::metadata(&out_path).expect("output metadata");
    assert_eq!(meta.len(), total, "output file length");
    let mut file = std::fs::File::open(&out_path).expect("open output");
    check_offset(&mut file, 0);
    check_offset(&mut file, total / 2);
    if total > 10_000 {
        check_offset(&mut file, total - 4096);
    }
    println!(
        "downloaded {} MiB in {:.1}s ({:.1} MiB/s) across {} chunks",
        total / (1024 * 1024),
        elapsed.as_secs_f64(),
        (total as f64 / (1024.0 * 1024.0)) / elapsed.as_secs_f64().max(f64::EPSILON),
        done.chunks.len()
    );
}
