//! Core data model shared between the engine and the (Tauri) frontend.
//! All types are `Serialize` so they can be sent across the Tauri bridge.

use chrono::{DateTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Stable identifier for a download (UUID v4 string).
pub type DownloadId = String;

/// Absolute filesystem path behind a `file://` URL, if `url` is one.
pub fn file_url_path(url: &str) -> Option<PathBuf> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    if parsed.scheme() != "file" {
        return None;
    }
    parsed.to_file_path().ok()
}

/// Resolve a dropped local source: a `file://` URL or an absolute OS path.
///
/// The window accepts both forms because apps differ in what they put on
/// the clipboard/drag payload. Relative paths are rejected — resolving
/// them against the process working directory would point at an
/// unrelated file.
pub fn resolve_local_source(source: &str) -> Option<PathBuf> {
    let raw = source.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(parsed) = url::Url::parse(raw) {
        if parsed.scheme() == "file" {
            return parsed.to_file_path().ok();
        }
    }
    let path = PathBuf::from(raw);
    path.is_absolute().then_some(path)
}

/// Encode an absolute local path as a `file://` URL for `Download.url`.
pub fn file_url_for_path(path: &Path) -> Option<String> {
    url::Url::from_file_path(path).ok().map(|url| url.to_string())
}

/// Lifecycle state of a single download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    /// Waiting for a free download slot.
    Queued,
    /// Probing the remote (HEAD / range probe).
    Connecting,
    /// Actively transferring bytes.
    Downloading,
    /// User paused; can be resumed.
    Paused,
    /// Finished successfully.
    Completed,
    /// Failed (see `Download.error`).
    Error,
    /// User cancelled.
    Canceled,
    /// Waiting for a scheduled start time.
    Scheduled,
}

/// One contiguous byte range of a download. For a segmented download there are
/// `connections_per_download` chunks; a single-connection fallback has one chunk.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChunkState {
    /// 0-based index within the download.
    pub index: usize,
    /// Inclusive start byte offset of this chunk's *full* range.
    pub start: u64,
    /// Inclusive end byte offset of this chunk's *full* range.
    pub end: u64,
    /// Bytes already retrieved within this chunk (drives resume).
    pub downloaded: u64,
}

impl ChunkState {
    /// Total bytes in the chunk's full range (end is inclusive).
    /// Returns `u64::MAX` for the open-ended chunk (`end == u64::MAX`)
    /// since the resource has no known total length.
    pub fn size(&self) -> u64 {
        if self.end == u64::MAX {
            return u64::MAX;
        }
        self.end.saturating_sub(self.start) + 1
    }

    /// Bytes still missing in this chunk.
    pub fn remaining(&self) -> u64 {
        self.size().saturating_sub(self.downloaded)
    }

    /// Absolute file offset where the already-downloaded portion ends.
    pub fn resume_offset(&self) -> u64 {
        self.start + self.downloaded
    }
}

/// Checksum algorithms the engine can verify after a transfer finishes.
///
/// Serialized on the wire (and inside the SQLite `checksum` JSON blob)
/// as a lowercase string — `"md5"`, `"sha1"`, `"sha256"`, `"sha512"` —
/// which is what the frontend's algorithm dropdown sends. The
/// [`ChecksumAlgorithm::parse`] helper additionally accepts the common
/// command-line-tool spellings (`sha256sum`, `sha-256`, …) so a digest
/// pasted from a `.sha256` / `.md5` file works regardless of how it
/// was labelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChecksumAlgorithm {
    Md5,
    Sha1,
    Sha256,
    Sha512,
}

impl ChecksumAlgorithm {
    /// Every supported algorithm, in dropdown display order.
    pub const ALL: [ChecksumAlgorithm; 4] = [
        ChecksumAlgorithm::Md5,
        ChecksumAlgorithm::Sha1,
        ChecksumAlgorithm::Sha256,
        ChecksumAlgorithm::Sha512,
    ];

    /// Canonical lowercase wire name (what the frontend sends and
    /// what gets persisted in the `checksum` JSON blob).
    pub fn as_str(self) -> &'static str {
        match self {
            ChecksumAlgorithm::Md5 => "md5",
            ChecksumAlgorithm::Sha1 => "sha1",
            ChecksumAlgorithm::Sha256 => "sha256",
            ChecksumAlgorithm::Sha512 => "sha512",
        }
    }

    /// Parse a user- / API-supplied algorithm name. Case-insensitive
    /// and tolerant of the `-`/`_` separators and the `*sum` suffix
    /// used by the coreutils-style tools (`md5sum`, `sha256sum`, …).
    /// Returns `None` for anything the engine cannot compute, so
    /// callers can reject it with a clear error instead of silently
    /// skipping verification.
    pub fn parse(raw: &str) -> Option<ChecksumAlgorithm> {
        // Normalize: lowercase, keep only ASCII alphanumerics — this
        // collapses "SHA-256", "sha_256" and "sha256sum" onto the
        // same key ("sha256sum" is handled explicitly below).
        let normalized: String = raw
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        match normalized.as_str() {
            "md5" | "md5sum" => Some(ChecksumAlgorithm::Md5),
            "sha1" | "sha1sum" => Some(ChecksumAlgorithm::Sha1),
            "sha256" | "sha256sum" => Some(ChecksumAlgorithm::Sha256),
            "sha512" | "sha512sum" => Some(ChecksumAlgorithm::Sha512),
            _ => None,
        }
    }
}

/// Optional integrity check to run after the file is fully written.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecksumSpec {
    /// Algorithm name understood by the engine. Free-form on the
    /// wire for backwards compatibility; the engine resolves it
    /// through [`ChecksumAlgorithm::parse`] and rejects downloads
    /// whose algorithm it cannot compute. Currently supported:
    /// `md5`, `sha1`, `sha256`, `sha512` (plus the `sha256sum`-style
    /// spellings — see [`ChecksumAlgorithm::parse`]).
    pub algorithm: String,
    /// Expected hex digest (lowercase; comparison is case-insensitive).
    pub expected: String,
}

/// Segment-level progress for a manifest-backed download (HLS today).
///
/// `chunks` cannot express this. A chunk is a byte range that resumes
/// from a byte offset; an HLS segment is a whole request whose bytes
/// must land in playlist order, and a resumed HLS download is "the first
/// N segments", not "the first N bytes". The UI needs the three numbers
/// to draw a per-segment map instead of a lie about there being no
/// chunks at all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentProgress {
    /// Segments the playlist lists.
    pub total: usize,
    /// Segments already appended to the output file.
    pub done: usize,
    /// Segment fetches in flight right now. `0` when idle, paused, or
    /// when the download is running with a single connection.
    pub active: usize,
}

/// A single managed download.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: DownloadId,
    pub url: String,
    pub filename: String,
    pub save_path: PathBuf,
    /// `None` until the remote size is known.
    pub total_size: Option<u64>,
    /// Total bytes written across all chunks.
    pub downloaded: u64,
    pub status: DownloadStatus,
    pub category: Option<String>,
    pub content_type: Option<String>,
    pub chunks: Vec<ChunkState>,
    /// Per-download speed cap in bytes/sec (`None` = inherit global).
    pub speed_limit: Option<u64>,
    /// Per-download proxy override (`None` = use global / direct).
    pub proxy: Option<String>,
    pub checksum: Option<ChecksumSpec>,
    /// Set when `status == Error`.
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    /// Whether the server advertised range support (drive resume/segmentation).
    pub can_resume: bool,
    /// User-controlled queue position. Lower values run first; the
    /// scheduler picks the next-eligible download with the smallest
    /// `sort_key` (then `created_at` as a tie-breaker). Reorders
    /// space new keys by 1000 to leave room for interleaving.
    #[serde(default)]
    pub sort_key: i64,
    /// User priority: `0` = low, `1` = normal (default), `2` = high.
    /// Higher-priority downloads run before lower-priority ones when
    /// the slot budget is full and a new slot opens.
    #[serde(default = "default_priority")]
    pub priority: u8,
    /// Per-download HTTP headers to add to every request. The
    /// keys are header names (case-insensitive on the wire, but
    /// stored exactly as the user typed them), the values are
    /// the raw header values. Use this for `Referer`, custom
    /// `User-Agent`, `Authorization: Bearer …`, etc.
    ///
    /// Restricted headers (`Host`, `Content-Length`,
    /// `Accept-Encoding`) are filtered out at the engine
    /// boundary — reqwest refuses to set them anyway, and we
    /// want a clear error rather than a silent drop.
    #[serde(default)]
    pub headers: std::collections::BTreeMap<String, String>,
    /// Optional HTTP authentication. The engine uses these
    /// credentials to add an `Authorization` header to every
    /// request; if the server returns 401 and the
    /// `Authorization` header was already present, the request
    /// is retried with the `Bearer` scheme (i.e. it converts
    /// to a bearer token without the user having to do
    /// anything).
    #[serde(default)]
    pub auth: Option<AuthSpec>,
    /// Mirror URLs to fall back to when the primary URL fails.
    /// The engine tries `url` first; on transient failure
    /// (4xx/5xx/timeout), it moves to `mirrors[0]`, then
    /// `mirrors[1]`, and so on. The first mirror to return a
    /// successful probe becomes the new "primary" for the
    /// remainder of the transfer; subsequent chunks reuse it.
    /// Empty by default.
    #[serde(default)]
    pub mirrors: Vec<String>,
    /// Optional media manifest hint. When the URL points at an
    /// HLS `.m3u8` or DASH `.mpd` manifest, the engine's task
    /// layer dispatches to the matching segment downloader
    /// (`run_hls_download` / `run_dash_download`). `None` means
    /// "plain HTTP" (the default path).
    #[serde(default)]
    pub media: Option<MediaKind>,
    /// `Some` only for manifest-backed downloads. `chunks` stays empty
    /// for those (segments are not byte ranges), so this is what the
    /// row renders instead.
    #[serde(default)]
    pub segment_progress: Option<SegmentProgress>,
}

/// HLS / DASH manifest kinds. The presence of `Some(kind)`
/// tells the engine to dispatch to the matching segment
/// downloader instead of the plain HTTP path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    /// HTTP Live Streaming manifest (`.m3u8`).
    Hls,
    /// MPEG-DASH manifest (`.mpd`).
    Dash,
}

/// Per-download authentication.
///
/// `Basic` sends `Authorization: Basic base64(user:pass)`.
/// `Bearer` sends `Authorization: Bearer <token>`.
/// `Digest` is a future-proofing placeholder; the engine
/// currently downgrades to `Basic` and surfaces a clear
/// error in the download's `error` field.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum AuthSpec {
    Basic { username: String, password: String },
    Bearer { token: String },
    Digest { username: String, password: String },
}

fn default_priority() -> u8 {
    1
}

/// Symbolic priority constants. The wire format stays a small
/// integer so adding new tiers doesn't require a protocol bump, but
/// the constants are public so the rest of the engine (scheduler,
/// Tauri command surface, frontend) refers to a name.
pub const PRIORITY_LOW: u8 = 0;
pub const PRIORITY_NORMAL: u8 = 1;
pub const PRIORITY_HIGH: u8 = 2;

/// One completed download in the append-only `history` table.
///
/// History is written once when a download finishes and survives the
/// download row's removal. The History view reads it to offer
/// "download again" after an item has been cleaned out of the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: i64,
    pub download_id: Option<String>,
    pub url: String,
    pub filename: String,
    pub size: Option<u64>,
    pub finished_at: Option<String>,
    pub category: Option<String>,
    pub checksum_ok: Option<bool>,
}

impl Download {
    /// Create a fresh, queued download for `url` with a generated id.
    pub fn new(url: impl Into<String>) -> Self {
        Download {
            id: Uuid::new_v4().to_string(),
            url: url.into(),
            filename: String::new(),
            save_path: PathBuf::from("."),
            total_size: None,
            downloaded: 0,
            status: DownloadStatus::Queued,
            category: None,
            content_type: None,
            chunks: Vec::new(),
            speed_limit: None,
            proxy: None,
            checksum: None,
            error: None,
            created_at: Utc::now(),
            finished_at: None,
            can_resume: false,
            sort_key: 0,
            priority: default_priority(),
            headers: std::collections::BTreeMap::new(),
            auth: None,
            mirrors: Vec::new(),
            media: None,
            segment_progress: None,
        }
    }

    /// Detect an HLS manifest and make the output name the *media* file
    /// rather than the playlist.
    ///
    /// A `.m3u8` URL is a table of contents: downloading it verbatim
    /// writes a few hundred bytes of text under the user's filename —
    /// the reported "it only downloaded the playlist" bug. `retarget`
    /// runs here as well as at download time because every entry point
    /// (Tauri command, browser capture, resume from SQLite) must agree
    /// on the filename *before* the row is shown.
    pub fn normalize_media(&mut self) {
        if let Some(source) = file_url_path(&self.url) {
            // A dropped local file is imported (copied), never parsed as
            // a manifest — even when its name ends in `.m3u8` / `.mpd`.
            self.media = None;
            self.can_resume = false;
            if self.filename.trim().is_empty() || self.filename == "download.bin" {
                if let Some(name) = source.file_name().and_then(|n| n.to_str()) {
                    self.filename = name.to_string();
                    match self.save_path.parent() {
                        Some(parent) if !parent.as_os_str().is_empty() => {
                            self.save_path = parent.join(name);
                        }
                        _ => self.save_path = PathBuf::from(name),
                    }
                }
            }
            return;
        }
        let is_http = self.url.starts_with("http://") || self.url.starts_with("https://");
        if self.media.is_none() && is_http {
            if crate::hls::is_hls_url(&self.url) {
                self.media = Some(MediaKind::Hls);
            } else if crate::dash::is_dash_url(&self.url) {
                self.media = Some(MediaKind::Dash);
            }
        }
        if self.media == Some(MediaKind::Hls) {
            self.retarget_extension("ts");
            // HLS progress is tracked per segment (`HlsProgress`
            // sidecar), not as byte ranges, so the generic chunk resume
            // maths does not apply.
            self.can_resume = false;
        } else if self.media == Some(MediaKind::Dash) {
            // DASH segments assemble into an MP4 (or the container the
            // manifest's MIME type implies, retargeted at download time).
            self.retarget_extension("mp4");
            self.can_resume = false;
        }
    }

    /// Replace the filename's extension, keeping `save_path` in sync.
    ///
    /// Used by the HLS path twice: `.m3u8` → `.ts` when the row is
    /// created, and `.ts` → `.mp4` for fMP4 playlists (where the
    /// concatenated output really is an MP4).
    pub fn retarget_extension(&mut self, extension: &str) {
        let suffix = format!(".{extension}");
        if self.filename.to_ascii_lowercase().ends_with(&suffix) {
            return;
        }
        let stem = std::path::Path::new(self.filename.trim())
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let stem = if stem.is_empty() {
            "download".to_string()
        } else {
            stem
        };
        self.filename = format!("{stem}{suffix}");
        match self.save_path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => {
                self.save_path = parent.join(&self.filename);
            }
            // A bare filename (no directory yet): keep it in the same
            // "current directory" the path already implied.
            Some(_) => self.save_path = std::path::PathBuf::from(&self.filename),
            None => {}
        }
    }

    /// Completion fraction in `[0.0, 1.0]`; `0.0` when size unknown.
    pub fn fraction(&self) -> f64 {
        match self.total_size {
            Some(total) if total > 0 => (self.downloaded as f64 / total as f64).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    /// `true` once every byte is accounted for.
    pub fn is_complete(&self) -> bool {
        matches!(self.total_size, Some(t) if t > 0 && t == self.downloaded)
    }

    /// The path the chunk workers actually write to. During a
    /// transfer the bytes land in `<save_path>.part` so a
    /// crash mid-transfer can't leave the user with a
    /// half-written file at the final filename. On success
    /// the task layer renames `.part` → `save_path`
    /// atomically. On resume, the on-disk verifier checks the
    /// `.part` file (if present) against `chunk.downloaded`
    /// and resets the chunks if the disk is behind.
    pub fn part_path(&self) -> std::path::PathBuf {
        let mut p = self.save_path.as_os_str().to_owned();
        p.push(".part");
        std::path::PathBuf::from(p)
    }
}

/// Category that auto-routes downloads by file extension to a folder.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub name: String,
    /// Lower-case extensions without the dot, e.g. `["mp4", "mkv"]`.
    pub extensions: Vec<String>,
    pub directory: PathBuf,
}

/// One time-of-day bandwidth window.
///
/// The window is half-open `[start, end)` in **local time**. A window
/// that wraps midnight (`start > end`, e.g. 22:00 → 06:00) covers both
/// ends. `start == end` means the whole day, which is how "always use
/// this cap" is expressed without a separate toggle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BandwidthSchedule {
    /// `(hour, minute)`; hour 24 is accepted for an end of `24:00`.
    pub start: (u8, u8),
    pub end: (u8, u8),
    /// Cap in bytes/sec while the window is active; `None` = unlimited.
    pub limit: Option<u64>,
}

fn minute_of_day(t: (u8, u8)) -> u32 {
    ((t.0 as u32) * 60 + t.1 as u32).min(1440)
}

impl BandwidthSchedule {
    fn covers(&self, minute: u32) -> bool {
        let start = minute_of_day(self.start);
        let end = minute_of_day(self.end);
        let minute = minute.min(1439);
        if start == end {
            // An equal pair is a full-day window.
            return true;
        }
        if start < end {
            minute >= start && minute < end
        } else {
            minute >= start || minute < end
        }
    }
}

/// Proxy policy for downloads. Serialised as a camelCase string on the wire
/// so the frontend can drive it directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProxyMode {
    /// Direct connection — no proxy, regardless of environment variables.
    None,
    /// Honour the standard `HTTP_PROXY` / `HTTPS_PROXY` / `NO_PROXY` env vars
    /// (lower-case accepted on Windows). reqwest reads these directly.
    System,
    /// Use the `proxy` URL configured in settings (or per-download override).
    Manual,
}

impl Default for ProxyMode {
    fn default() -> Self {
        ProxyMode::System
    }
}

/// Global + per-download engine settings (persisted to disk).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Max simultaneous downloads.
    pub max_concurrent_downloads: usize,
    /// Connections used per download (segmentation factor).
    pub connections_per_download: usize,
    /// Default save directory.
    pub default_directory: PathBuf,
    /// Global speed cap in bytes/sec (`None` = unlimited).
    pub speed_limit_global: Option<u64>,
    pub categories: Vec<Category>,
    /// Proxy policy (None / System / Manual). `None` here means "no proxy ever";
    /// this is independent of the legacy `proxy: Option<String>` field, which
    /// carries the Manual URL.
    #[serde(default)]
    pub proxy_mode: ProxyMode,
    /// Manual proxy URL (`http://…`, `https://…`, `socks5://…`). Used when
    /// `proxy_mode == Manual`, and also kept for backwards compatibility so
    /// older clients / configs that only set this still get a proxy.
    pub proxy: Option<String>,
    pub clipboard_monitor: bool,
    pub close_to_tray: bool,
    /// Allowed schedule window (24h). `None` means always allowed.
    pub schedule_enabled: bool,
    pub schedule_start: (u8, u8),
    pub schedule_end: (u8, u8),
    /// Time-of-day global bandwidth caps (local time). While a window is
    /// active its cap replaces `speed_limit_global`; overlapping windows
    /// use the most restrictive cap; outside every window the base global
    /// cap applies. An active window with `limit: None` is unlimited.
    #[serde(default)]
    pub bandwidth_schedules: Vec<BandwidthSchedule>,
}

impl Settings {
    /// Resolve the effective global proxy URL to use, given the policy and the
    /// current process environment. `None` means "connect directly".
    pub fn effective_proxy_url(&self) -> Option<String> {
        match self.proxy_mode {
            ProxyMode::None => None,
            ProxyMode::System => std::env::var("HTTPS_PROXY")
                .or_else(|_| std::env::var("https_proxy"))
                .or_else(|_| std::env::var("HTTP_PROXY"))
                .or_else(|_| std::env::var("http_proxy"))
                .ok()
                .filter(|s| !s.is_empty()),
            ProxyMode::Manual => self.proxy.clone().filter(|s| !s.is_empty()),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let default_directory = directories::UserDirs::new()
            .map(|u| u.download_dir().unwrap_or_else(|| u.home_dir()).to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        Settings {
            max_concurrent_downloads: 3,
            connections_per_download: 8,
            default_directory,
            speed_limit_global: None,
            categories: Vec::new(),
            proxy_mode: ProxyMode::default(),
            proxy: None,
            clipboard_monitor: true,
            close_to_tray: true,
            schedule_enabled: false,
            schedule_start: (0, 0),
            schedule_end: (23, 59),
            bandwidth_schedules: Vec::new(),
        }
    }
}

impl Settings {
    /// `true` when downloads are currently allowed to run.
    ///
    /// When scheduling is disabled this is always `true`. Otherwise the current
    /// time is tested against the inclusive `schedule_start`..=`schedule_end`
    /// window, which may wrap past midnight (e.g. `22:00`–`06:00`). This
    /// method reads the wall-clock components of the `DateTime` it is given;
    /// the scheduler passes local time (see [`Self::in_schedule_window_local`]).
    pub fn in_schedule_window(&self, now: chrono::DateTime<chrono::Utc>) -> bool {
        self.window_contains(now.hour() as u32 * 60 + now.minute() as u32)
    }

    /// The schedule window tested against a local clock — what the
    /// manager's scheduler loop uses, so "22:00" means the user's 22:00.
    pub fn in_schedule_window_local(&self, now: chrono::DateTime<chrono::Local>) -> bool {
        self.window_contains(now.hour() as u32 * 60 + now.minute() as u32)
    }

    fn window_contains(&self, now_min: u32) -> bool {
        if !self.schedule_enabled {
            return true;
        }
        let start_min = self.schedule_start.0 as u32 * 60 + self.schedule_start.1 as u32;
        let end_min = self.schedule_end.0 as u32 * 60 + self.schedule_end.1 as u32;
        if start_min <= end_min {
            now_min >= start_min && now_min <= end_min
        } else {
            // Window wraps past midnight.
            now_min >= start_min || now_min <= end_min
        }
    }

    /// Effective global cap for a local minute-of-day.
    ///
    /// With no active bandwidth window this is the normal global cap.
    /// Once at least one window is active, the window(s) take over: the
    /// most restrictive `Some(limit)` wins, and if every active window is
    /// `None` the cap is unlimited (a scheduled "free window" overrides a
    /// base global limit). Per-download caps still apply on top of this
    /// through the combined limiter.
    pub fn effective_global_limit_at(&self, minute: u32) -> Option<u64> {
        let active: Vec<&BandwidthSchedule> = self
            .bandwidth_schedules
            .iter()
            .filter(|s| s.covers(minute))
            .collect();
        if active.is_empty() {
            return self.speed_limit_global;
        }
        active.iter().filter_map(|s| s.limit).min()
    }

    /// Effective global cap for a local clock value.
    pub fn effective_global_limit(
        &self,
        now: chrono::DateTime<chrono::Local>,
    ) -> Option<u64> {
        self.effective_global_limit_at(now.hour() as u32 * 60 + now.minute() as u32)
    }

    /// Effective global cap right now (local time).
    pub fn effective_global_limit_now(&self) -> Option<u64> {
        let minute = {
            let now = chrono::Local::now();
            now.hour() as u32 * 60 + now.minute() as u32
        };
        self.effective_global_limit_at(minute)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(h: u8, m: u8) -> chrono::DateTime<chrono::Utc> {
        chrono::Utc
            .with_ymd_and_hms(2024, 1, 1, h as u32, m as u32, 0)
            .unwrap()
    }

    #[test]
    fn window_always_open_when_disabled() {
        let mut s = Settings::default();
        s.schedule_enabled = false;
        assert!(s.in_schedule_window(at(3, 14)));
    }

    #[test]
    fn window_simple_range() {
        let mut s = Settings::default();
        s.schedule_enabled = true;
        s.schedule_start = (9, 0);
        s.schedule_end = (17, 0);
        assert!(s.in_schedule_window(at(12, 0)));
        assert!(!s.in_schedule_window(at(8, 59)));
        assert!(!s.in_schedule_window(at(17, 1)));
    }

    #[test]
    fn window_wraps_midnight() {
        let mut s = Settings::default();
        s.schedule_enabled = true;
        s.schedule_start = (22, 0);
        s.schedule_end = (6, 0);
        assert!(s.in_schedule_window(at(23, 0)));
        assert!(s.in_schedule_window(at(0, 0)));
        assert!(s.in_schedule_window(at(5, 59)));
        assert!(!s.in_schedule_window(at(12, 0)));
        assert!(!s.in_schedule_window(at(21, 59)));
    }

    // ── Proxy resolution ───────────────────────────────────────

    /// Tests that touch the process-wide proxy env vars must run under this
    /// lock — Cargo runs tests in parallel and a sibling test clearing the
    /// env between our `set_var` and our `assert_eq` causes spurious
    /// failures.
    static PROXY_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn with_clean_env<F: FnOnce()>(f: F) {
        // Snapshot and clear the proxy env vars so tests don't leak into each other.
        let _guard = PROXY_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let keys = [
            "HTTP_PROXY", "http_proxy",
            "HTTPS_PROXY", "https_proxy",
            "ALL_PROXY", "all_proxy",
            "NO_PROXY", "no_proxy",
        ];
        let saved: Vec<(&str, Option<String>)> = keys
            .iter()
            .map(|k| (*k, std::env::var(k).ok()))
            .collect();
        for k in keys {
            std::env::remove_var(k);
        }
        f();
        for (k, v) in saved {
            if let Some(v) = v {
                std::env::set_var(k, v);
            } else {
                std::env::remove_var(k);
            }
        }
    }

    #[test]
    fn proxy_mode_none_never_returns_a_url() {
        with_clean_env(|| {
            std::env::set_var("HTTPS_PROXY", "http://from-env:8080");
            let mut s = Settings::default();
            s.proxy_mode = ProxyMode::None;
            s.proxy = Some("http://manual:3128".into());
            assert!(s.effective_proxy_url().is_none());
        });
    }

    #[test]
    fn proxy_mode_system_reads_https_proxy_first() {
        with_clean_env(|| {
            std::env::set_var("HTTP_PROXY", "http://from-env-http:8080");
            std::env::set_var("HTTPS_PROXY", "http://from-env-https:8443");
            let s = Settings {
                proxy_mode: ProxyMode::System,
                ..Settings::default()
            };
            assert_eq!(
                s.effective_proxy_url().as_deref(),
                Some("http://from-env-https:8443")
            );
        });
    }

    #[test]
    fn proxy_mode_system_falls_back_to_http_proxy() {
        with_clean_env(|| {
            std::env::set_var("HTTP_PROXY", "http://from-env-http:8080");
            let s = Settings {
                proxy_mode: ProxyMode::System,
                ..Settings::default()
            };
            assert_eq!(
                s.effective_proxy_url().as_deref(),
                Some("http://from-env-http:8080")
            );
        });
    }

    #[test]
    fn proxy_mode_system_no_env_means_direct() {
        with_clean_env(|| {
            let s = Settings {
                proxy_mode: ProxyMode::System,
                ..Settings::default()
            };
            assert!(s.effective_proxy_url().is_none());
        });
    }

    #[test]
    fn proxy_mode_manual_uses_settings_url() {
        let mut s = Settings::default();
        s.proxy_mode = ProxyMode::Manual;
        s.proxy = Some("socks5://localhost:1080".into());
        assert_eq!(
            s.effective_proxy_url().as_deref(),
            Some("socks5://localhost:1080")
        );
    }

    #[test]
    fn proxy_mode_manual_with_empty_url_falls_back_to_direct() {
        let mut s = Settings::default();
        s.proxy_mode = ProxyMode::Manual;
        s.proxy = Some("".into());
        assert!(s.effective_proxy_url().is_none());
    }

    #[test]
    fn settings_roundtrip_preserves_proxy_mode() {
        let mut s = Settings::default();
        s.proxy_mode = ProxyMode::Manual;
        s.proxy = Some("http://manual:3128".into());
        let json = serde_json::to_string(&s).unwrap();
        // camelCase on the wire
        assert!(json.contains("\"proxyMode\":\"manual\""));
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.proxy_mode, ProxyMode::Manual);
        assert_eq!(back.proxy.as_deref(), Some("http://manual:3128"));
    }

    #[test]
    fn settings_old_json_without_proxy_mode_defaults_to_system() {
        // Simulate a row written by an older build (no `proxyMode` field).
        let old = r#"{
            "maxConcurrentDownloads": 3,
            "connectionsPerDownload": 8,
            "defaultDirectory": "/tmp",
            "speedLimitGlobal": null,
            "categories": [],
            "proxy": null,
            "clipboardMonitor": true,
            "closeToTray": true,
            "scheduleEnabled": false,
            "scheduleStart": [0, 0],
            "scheduleEnd": [23, 59]
        }"#;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(s.proxy_mode, ProxyMode::System);
    }

    #[test]
    fn local_source_helpers_accept_file_urls_and_absolute_paths() {
        let path = "/home/user/My File.zip";
        let url = file_url_for_path(std::path::Path::new(path)).expect("file url");
        assert!(url.starts_with("file:///home/user/"), "{url}");
        assert_eq!(file_url_path(&url).as_deref(), Some(std::path::Path::new(path)));
        assert_eq!(
            resolve_local_source(&url).as_deref(),
            Some(std::path::Path::new(path))
        );
        assert_eq!(
            resolve_local_source(path).as_deref(),
            Some(std::path::Path::new(path))
        );
        assert!(resolve_local_source("relative/file.zip").is_none());
        assert!(resolve_local_source("https://example.com/file.zip").is_none());
        assert!(file_url_path("https://example.com/file.zip").is_none());
    }

    #[test]
    fn a_local_manifest_named_file_is_imported_not_expanded() {
        let url = file_url_for_path(std::path::Path::new("/tmp/show.m3u8")).expect("file url");
        let mut d = Download::new(url);
        d.save_path = PathBuf::from("/downloads/download.bin");
        d.filename = "download.bin".into();
        d.normalize_media();
        assert_eq!(d.media, None, "a local .m3u8 is a file to copy, not a playlist");
        assert_eq!(d.filename, "show.m3u8");
        assert_eq!(d.save_path, PathBuf::from("/downloads/show.m3u8"));
    }

    #[test]
    fn bandwidth_windows_override_the_base_limit_with_the_strictest_active_cap() {
        let mut s = Settings::default();
        s.speed_limit_global = Some(777);
        s.bandwidth_schedules = vec![
            BandwidthSchedule { start: (18, 0), end: (24, 0), limit: Some(100) },
            BandwidthSchedule { start: (22, 0), end: (6, 0), limit: Some(50) },
            BandwidthSchedule { start: (0, 0), end: (9, 0), limit: None },
        ];
        assert_eq!(s.effective_global_limit_at(12 * 60), Some(777), "gap keeps the base limit");
        assert_eq!(s.effective_global_limit_at(17 * 60 + 59), Some(777));
        assert_eq!(s.effective_global_limit_at(18 * 60), Some(100), "window opens inclusively");
        assert_eq!(s.effective_global_limit_at(23 * 60), Some(50), "overlap → strictest");
        assert_eq!(s.effective_global_limit_at(5 * 60), Some(50), "overnight window");
        assert_eq!(
            s.effective_global_limit_at(8 * 60),
            None,
            "an active unlimited window overrides the base limit"
        );
    }

    #[test]
    fn bandwidth_window_with_equal_ends_is_all_day() {
        let mut s = Settings::default();
        s.speed_limit_global = Some(999);
        s.bandwidth_schedules = vec![BandwidthSchedule {
            start: (7, 0),
            end: (7, 0),
            limit: Some(10),
        }];
        for minute in [0, 7 * 60, 12 * 60, 23 * 60 + 59] {
            assert_eq!(s.effective_global_limit_at(minute), Some(10), "minute {minute}");
        }
    }

    #[test]
    fn bandwidth_schedules_default_to_empty_when_missing_from_old_settings() {
        let old = r#"{
            "maxConcurrentDownloads": 3, "connectionsPerDownload": 8,
            "defaultDirectory": "/tmp", "speedLimitGlobal": null, "categories": [],
            "proxy": null, "clipboardMonitor": true, "closeToTray": true,
            "scheduleEnabled": false, "scheduleStart": [0, 0], "scheduleEnd": [23, 59]
        }"#;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert!(s.bandwidth_schedules.is_empty());
        assert_eq!(s.speed_limit_global, None);
    }
}
