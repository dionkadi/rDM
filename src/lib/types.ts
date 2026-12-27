// TypeScript mirrors of the Rust engine model (serialised as camelCase JSON).

export type DownloadStatus =
 | "queued"
 | "connecting"
 | "downloading"
 | "paused"
 | "completed"
 | "error"
 | "canceled"
 | "scheduled";

export type ProxyMode = "none" | "system" | "manual";

export interface ChunkState {
 index: number;
 start: number;
 end: number;
 downloaded: number;
}

export interface ChecksumSpec {
 algorithm: string;
 expected: string;
}

/**
 * Segment-level progress for a manifest-backed download (HLS).
 * `chunks` is empty for those — a segment is a whole request, not a
 * byte range — so the row renders this instead.
 */
export interface SegmentProgress {
 /** Segments the playlist lists. */
 total: number;
 /** Segments already appended to the output file. */
 done: number;
 /** Segment fetches in flight right now (0 when idle or paused). */
 active: number;
}

export interface Download {
 id: string;
 url: string;
 filename: string;
 savePath: string;
 totalSize: number | null;
 downloaded: number;
 status: DownloadStatus;
 category: string | null;
 contentType: string | null;
 chunks: ChunkState[];
 speedLimit: number | null;
 proxy: string | null;
 checksum: ChecksumSpec | null;
 error: string | null;
 createdAt: string;
 finishedAt: string | null;
 canResume: boolean;
 /** User-controlled queue position. Smaller values run first. */
 sortKey: number;
 /** 0 = low, 1 = normal (default), 2 = high. */
 priority: number;
 /**
  * Set when the URL is a media manifest rather than a file. `"hls"`
  * rows are a playlist expanded into segments (see
  * `crates/engine/src/task.rs::run_hls_download`), so their progress is
  * segment-shaped and `chunks` stays empty.
  */
 media?: "hls" | "dash" | null;
 /** Present only for playlist downloads; see `SegmentProgress`. */
 segmentProgress?: SegmentProgress | null;
}

export interface Category {
 id: string;
 name: string;
 extensions: string[];
 directory: string;
}

/** One row of the append-only completion log (`history` table). */
export interface HistoryEntry {
 id: number;
 downloadId: string | null;
 url: string;
 filename: string;
 size: number | null;
 /** RFC 3339 timestamp, or null for a legacy row. */
 finishedAt: string | null;
 category: string | null;
 checksumOk: boolean | null;
}

export interface Settings {
 maxConcurrentDownloads: number;
 connectionsPerDownload: number;
 defaultDirectory: string;
 speedLimitGlobal: number | null;
 categories: Category[];
 /** Manual proxy URL (used when `proxyMode === "manual"`). */
 proxy: string | null;
 /** Proxy policy. `undefined` is tolerated for backward compat (old rows). */
 proxyMode?: ProxyMode;
 clipboardMonitor: boolean;
 closeToTray: boolean;
 scheduleEnabled: boolean;
 scheduleStart: [number, number];
 scheduleEnd: [number, number];
 /** Local-time global bandwidth windows; active windows override speedLimitGlobal. */
 bandwidthSchedules: BandwidthSchedule[];
}

/** One time-of-day bandwidth window (`start == end` means all day). */
export interface BandwidthSchedule {
 /** Inclusive start, `[hour, minute]` local time. */
 start: [number, number];
 /** Exclusive end, `[hour, minute]` local time; hour 24 means midnight. */
 end: [number, number];
 /** Cap in bytes/sec while active; null = unlimited. */
 limit: number | null;
}

// Payload for the `captured` variant of `FrontendEvent`. Sent
// from the Tauri side when the browser extension's native
// host forwards a URL to DM. The frontend shows an IDM-style
// confirmation dialog before the URL is actually queued.
export interface CapturedUrl {
 /** Where the capture came from. One of `"browser-click"`,
  *  `"browser-save-as"`, `"browser-grab"`, `"native-host"`,
  *  `"unknown"`. Used to label the dialog title. */
 source: string;
 /** The raw URL the browser handed us. */
 url: string;
 /** Second half of a video+audio pair (DASH). When set, the capture
  *  is ONE logical download: both halves are queued from a single
  *  confirmation and automatically merged into one playable file
  *  (ffmpeg) once both finish. `null`/absent for ordinary captures. */
 pairSecond?: string | null;
 /** Filename extracted from the URL path / Content-Disposition
  *  on the Rust side. The user can edit this in the dialog. */
 suggestedFilename: string;
 /** The user's default save directory at the time of capture.
  *  The dialog shows this as the default; the user can pick a
  *  category and the resolved save path is what `add_download`
  *  will actually use. */
 defaultSaveDir: string;
 /** `Referer` header value the browser captured for the
  *  *source* page (i.e. the page that contained the link
  *  the user clicked). This is the high-leverage auth hint
  *  for the Tier-1 "Referer / user-agent per download" item:
  *  the frontend pre-fills the per-download Referer row
  *  with this value, and the user can confirm or edit
  *  before clicking "Download". `null` when the browser
  *  didn't send one (e.g. a copy-paste capture with no
  *  originating page). */
 referer: string | null;
 /** User-Agent the browser was using at the time of
  *  capture. Some servers gate downloads on UA fingerprint
  *  (e.g. mobile-only mirrors) so pre-filling this in the
  *  per-download headers is the path of least surprise.
  *  `null` when the native host didn't relay one. */
 userAgent: string | null;
 /** Page metadata harvested by the grab (title / upload date /
  *  uploader). Pre-fills a meaningful filename and is written into
  *  the merged file's container tags. Absent when the page offered
  *  nothing. */
 metaTitle?: string | null;
 metaDate?: string | null;
 metaArtist?: string | null;
 /** Monotonic ID for dedupe. If the same URL comes in twice in
  *  quick succession (e.g. double-click) the frontend can drop
  *  the second one. */
 nonce: string;
}

// Discriminated union emitted on the "download-event" channel.
// Note: Rust uses #[serde(tag = "kind", rename_all = "camelCase")] which
// serializes enum variants with their fields FLATTENED at the top level.
// The TypeScript types must match this flat structure (no nested "download" wrapper).
export type FrontendEvent =
 | ({ kind: "added" } & Download)
 | ({ kind: "progress" } & Download)
 | ({ kind: "statusChanged" } & Download)
 | ({ kind: "completed" } & Download)
 | ({ kind: "error" } & Download)
 | { kind: "removed"; id: string }
 | ({ kind: "captured" } & CapturedUrl); // Flat structure, no "download" wrapper

/** Human-readable label for a proxy mode. */
export const PROXY_MODE_LABEL: Record<ProxyMode, string> = {
 none: "No proxy",
 system: "System proxy",
 manual: "Manual",
};

/** Short description for a proxy mode, used in tooltips and the picker. */
export const PROXY_MODE_DESC: Record<ProxyMode, string> = {
 none: "Always connect directly. Ignore the system environment.",
 system: "Use the HTTP_PROXY / HTTPS_PROXY / NO_PROXY environment variables.",
 manual: "Use a specific proxy URL. Supports http://, https://, socks5://.",
};

// ── Browser cookies (per-download auth) ────────────────────────
//
// Returned by the `import_browser_cookies` Tauri command. The
// frontend shows a checklist of these so the user can pick
// which cookies to send with their next download. The
// `header` field is the pre-formatted `Cookie: a=1; b=2; …`
// value (ready to paste into the per-download headers
// dialog) and is what we actually send to the engine.

export type BrowserKind = "firefox" | "chromium";

export interface BrowserCookie {
 name: string;
 value: string;
 host: string;
 path: string;
 secure: boolean;
 /** Unix seconds; `null` = session cookie. */
 expiresUnix: number | null;
}

export interface CookieImportResult {
 count: number;
 /** Pre-formatted `Cookie:` header value (without the
  *  leading `Cookie:` token). The user can apply this as-is
  *  via the per-download headers dialog. */
 header: string;
 cookies: BrowserCookie[];
}

/** An external tool DM shells out to (currently only ffmpeg). */
export interface ToolInfo {
 name: string;
 /** Absolute path when found on `PATH`, else `null`. */
 path: string | null;
 /** First line of `<tool> -version`, else `null`. */
 version: string | null;
}

/**
 * Result of merging two DASH streams into one file.
 *
 * Merging is how a site that serves video as two independent streams
 * (video + audio) becomes a single playable file. See
 * `crates/engine/src/media.rs`.
 */
export interface MergeResult {
 outputPath: string;
 bytes: number;
 /** `mp4`, or `mkv` when the codecs are not MP4-compatible. */
 container: string;
 /**
 * Stream counts in the merged file. `null` when ffprobe is not
 * installed, in which case the merge succeeded per ffmpeg's exit
 * status but the result could not be verified.
 */
 videoStreams: number | null;
 audioStreams: number | null;
}
