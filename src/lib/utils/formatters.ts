// Formatting utilities — used across all components for consistent display

/**
 * Format a byte count as a human-readable string. The unit array
 * extends to **YB** (yottabyte) so values up to ~2^80 render as
 * "1024.0 YB" instead of the old "16777216.0 TB" bug (where
 * `u64::MAX` rounded through a double and then divided by
 * `1024^4` produced a meaningless number). Anything above 1024 YB
 * renders as ">1024 YB" rather than overflowing into scientific
 * notation or `Infinity`.
 */
export function fmtBytes(n: number | null | undefined, decimals = 1): string {
  if (n == null) return "—";
  if (n === 0) return "0 B";
  if (!Number.isFinite(n) || n < 0) return "—";
  const k = 1024;
  const sizes = ["B", "KB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"];
  const i = Math.min(Math.floor(Math.log(n) / Math.log(k)), sizes.length - 1);
  if (i === sizes.length - 1 && n >= k ** i) {
    // Top of the ladder. Don't divide further; show the cap with
    // a `+` so the user knows the value is at least this big.
    return `≥1024 ${sizes[i]}`;
  }
  return `${(n / k ** i).toFixed(i === 0 ? 0 : decimals)} ${sizes[i]}`;
}

export function fmtRate(bps: number | null | undefined, decimals = 1): string {
  if (bps == null || bps < 0) return "—";
  if (bps === 0) return "0 B/s";
  const k = 1024;
  const sizes = ["B/s", "KB/s", "MB/s", "GB/s"];
  const i = Math.min(Math.floor(Math.log(bps) / Math.log(k)), sizes.length - 1);
  return `${(bps / k ** i).toFixed(i === 0 ? 0 : decimals)} ${sizes[i]}`;
}

export function fmtPercent(
  downloaded: number,
  total: number | null | undefined,
): string {
  if (!total || total === 0) return "?";
  return `${((downloaded / total) * 100).toFixed(1)}%`;
}

export function fmtDuration(sec: number | null | undefined): string {
  if (sec == null || sec < 0) return "—";
  if (sec === 0) return "0s";
  if (sec < 60) return `${Math.round(sec)}s`;
  const m = Math.floor(sec / 60);
  const s = Math.round(sec % 60);
  if (m < 60) return `${m}m ${s}s`;
  const h = Math.floor(m / 60);
  const mm = m % 60;
  if (h < 24) return `${h}h ${mm}m`;
  const d = Math.floor(h / 24);
  return `${d}d ${h % 24}h`;
}

export function truncate(str: string, maxLen: number): string {
  if (str.length <= maxLen) return str;
  return str.slice(0, maxLen - 1) + "…";
}

export function filenameFromUrl(u: string): string {
  try {
    const path = new URL(u).pathname;
    const last = path.split("/").pop() || "";
    if (last) return decodeURIComponent(last);
  } catch {
    /* not a URL */
  }
  const fallback = u.split("/").pop()?.split("?")[0] || "download";
  return fallback || "download";
}

export function extOf(name: string): string {
  return name.split(".").pop()?.toLowerCase() || "";
}

export function isUrl(s: string): boolean {
  return /^https?:\/\/\S+$/i.test(s.trim());
}

/**
 * Split pasted or dropped text into unique http(s) URLs.
 *
 * URLs may be separated by any whitespace (spaces, tabs, newlines), so a
 * multi-line paste works; non-URL tokens (page titles, `#` comments from
 * a `text/uri-list`) are dropped, and duplicates keep their first
 * position. The composer, clipboard monitor and window drop handler all
 * go through this so a batch is parsed the same way everywhere.
 */
export function splitUrls(text: string): string[] {
  const seen = new Set<string>();
  const urls: string[] = [];
  for (const token of text.split(/\s+/)) {
    const url = token.trim();
    if (!url || !isUrl(url) || seen.has(url)) continue;
    seen.add(url);
    urls.push(url);
  }
  return urls;
}

/**
 * True for a dropped source that names a file on this machine: a
 * `file://` URL or an absolute OS path (POSIX `/...` or Windows `C:\...`).
 */
export function isLocalPathSource(raw: string): boolean {
  const s = raw.trim();
  if (!s) return false;
  if (/^file:\/\//i.test(s)) return true;
  if (/^[A-Za-z]:[\\/]/.test(s)) return true;
  return s.startsWith("/");
}

/**
 * Normalise a local source to a comparable path. `file://` URLs are
 * decoded (and a Windows `/C:/...` URL path loses its leading slash) so
 * the same file dropped through a `text/uri-list` and through Tauri's
 * native drop event dedupes to one key.
 */
export function localSourceKey(raw: string): string {
  const s = raw.trim();
  if (/^file:\/\//i.test(s)) {
    try {
      const path = decodeURIComponent(new URL(s).pathname);
      return /^\/[A-Za-z]:\//.test(path) ? path.slice(1) : path;
    } catch {
      return s;
    }
  }
  return s;
}

/**
 * Local file sources in dropped text and/or a `File` list (entries that
 * carry a `path`). File URLs in a `text/uri-list` are decoded; other
 * tokens are ignored. Deduped by normalised path.
 */
export function localPathsFromDrop(text: string, filePaths: string[] = []): string[] {
  const seen = new Set<string>();
  const sources: string[] = [];
  const add = (raw: string) => {
    const value = raw.trim();
    if (!value || !isLocalPathSource(value)) return;
    const key = localSourceKey(value);
    if (seen.has(key)) return;
    seen.add(key);
    sources.push(value);
  };
  for (const path of filePaths) add(path);
  for (const token of text.split(/\s+/)) add(token);
  return sources;
}
