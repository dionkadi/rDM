# DM — Maturity Roadmap

A structured list of features that would take DM from "technically working" to a
mature download manager that power users keep installed. Organized by tier of
maturity; within each tier by impact-per-effort.

**Top 5 (the ones to ship first):**

1. [x] Bulk select + bulk actions
2. [x] Drag-to-reorder + persistent priority
3. [x] Cookie import + per-download auth
4. [x] HLS / DASH support *(HLS and DASH end-to-end: manifest → segments → concat → remux/mux; see Tier 2)*
5. [x] Mirror failover

---

## Tier 1 — Non-negotiable for "mature" status

These are the ones users will hit the first day and notice as missing.

- [x] **Bulk operations** — shift/cmd-click multi-select, bulk pause/resume/remove/set-priority/set-speed-limit, sticky bulk-action bar, Cmd/Ctrl+A and Esc shortcuts, `aria-selected` rows. *(Top 5 #1)*
- [x] **Drag-to-reorder queue + persistent priority** — per-download priority + drag-to-reorder, order survives restart, scheduler respects order. *(Top 5 #2)*
- [x] **File-system features**
  - [x] Verify on disk vs `chunk.downloaded` on startup (avoid phantom "Completed" from stale bytes) *(engine: `verify_chunks_against_disk` in `manager.rs` runs on every loaded active download, adjusts per-chunk `downloaded` against actual `.part` size, truncates if ahead)*
  - [x] Safe rename: move `.part` → final filename only on success *(engine: `task.rs::run_download` does an atomic `std::fs::rename(.part, save_path)` only after all chunks complete and checksum verifies; on failure the `.part` is left in place and the final filename is never created)*
  - [x] Trash, not delete (use OS trash, recoverable) *(engine + Tauri: `trash_download` command uses the `trash` crate for cross-platform OS trash — macOS Finder Trash, Linux XDG Trash, Windows Recycle Bin; both single-row and bulk-trash paths; the per-row dropdown menu and the bulk action bar expose it)*
  - [x] "Open" / "Show in folder" / "Copy path" context-menu actions *(engine: `open_file` (launches OS default handler), `open_folder` (parent dir), `copy_text` (clipboard via Tauri plugin) — all wired into the DownloadCard action menu; the bulk action bar reuses `trash_download` for batch delete)*
- [x] **Site login / authentication handling**
  - [x] Browser cookie import (Firefox `cookies.sqlite`, Chromium `Cookies` on Linux; macOS/Windows Chromium encrypted → clear error) *(engine: `cookies` module with `read_browser_cookies`, `format_cookie_header`; Tauri: `import_browser_cookies` command; frontend: AuthSheet with cookie-import UI)*
  - [x] HTTP basic / digest / bearer / custom headers per download *(engine: per-download `headers: BTreeMap<String, String>` + `auth: Option<AuthSpec>` on `Download`; `set_download_auth` Tauri command; `AuthSheet` component in the frontend for the canonical edit experience)*
  - [x] Referer / user-agent per download (forwarded from extension) *(engine: `add_download` accepts `headers`; browser extension content script forwards `referer: location.href` + `userAgent: navigator.userAgent`; native host includes both in the JSON payload; Tauri `CapturedUrl` carries them; `CaptureSheet` pre-fills the per-download headers with toggles for "Send Referer from source page" / "Send browser User-Agent")*
- [ ] **Clipboard / drag-and-drop URL capture**
  - [x] Multiple URLs in one paste (whitespace/newline split, dedupe, batch-add) *(composer, clipboard monitor and window drop share `splitUrls()` in `src/lib/utils/formatters.ts`: whitespace/newline separated, duplicates removed, non-URL tokens ignored; the composer queues every URL and keeps only the rejected ones for retry; checksum stays single-URL. `test/formatters.test.mjs` covers the parser.)*
  - [ ] Drop a torrent/magnet URL handler (v1: clear error)
  - [x] Drag a file URL from another app *(a dropped local file — `file://` URI, absolute path, or Tauri's native file drop — is imported into the default download folder by `add_local_files` + `task::run_local_copy`: `.part` + atomic rename, pause/cancel, rate limit, progress persistence, checksum verification and history, same as an HTTP download; collisions get `name (n).ext`. Local `.m3u8`/`.mpd` names are copied verbatim, never parsed as manifests.)*

---

## Tier 2 — Good vs. great

- [x] **HLS / DASH / segmented stream download** — manifest fetch, variant selection, segment download with retry, `.ts` / `.mp4` concat (optional `ffmpeg` remux), per-segment resume. *(Top 5 #4 — **HLS and DASH done**: `crates/engine/src/hls.rs` parses master/media playlists (variants, audio renditions, `EXT-X-BYTERANGE`, `EXT-X-MAP`, `EXT-X-KEY` with mid-playlist rotation), `crates/engine/src/dash.rs` parses `.mpd` (`SegmentTemplate` with `$Number$`/`$Time$`/`SegmentTimeline`, `SegmentList`/`mediaRange`, `SegmentBase`, `BaseURL`), and `task::run_hls_download` / `task::run_dash_download` walk the segments into one `.ts`/`.mp4`, decrypt AES-128 (key fetch + PKCS#7), remux or mux to `.mp4` when ffmpeg is present and retarget the row; per-segment resume via a `.part.hls.json` sidecar. DASH video+audio representations and HLS masters with a separate audio rendition are merged with ffmpeg. A grabbed `.m3u8`/`.mpd` is renamed `.ts`/`.mp4` at add time, so the manifest text is never the payload. **Intentionally refused with a reason**: live playlists, SAMPLE-AES, DRM (`ContentProtection` / FairPlay `skd://`), encrypted fMP4 init.)*

- [ ] **Per-connection throttle detection for HLS (adaptive concurrency)** — *investigated, deliberately not implemented.* Some CDNs cap each TCP connection and let aggregate bandwidth grow with the number of connections; others cap the account/edge, where extra connections buy nothing. **There is no reliable pre-download probe.** A probe hits one edge node out of many (`fastplayplay.icu`-style services token-ise segment URLs across several hosts), a short sample of a few hundred KB measures TCP slow-start and BDP rather than the sustained rate, and telling "throttled per connection" apart from "high RTT" needs a *controlled comparison* (same moment, N=1 vs N=8 aggregate), which only exists during a real download. 8 × 1–2 MB of throwaway probe traffic per grab would cost more than it saves. Consequence: HLS runs a fixed `min(connections_per_download, 8)` — no adaptation. The honest version, if it is ever worth it, is a runtime A/B on the first ~20 % of the playlist: hold N=1 for a few segments to get a per-connection baseline, raise to N, and compare aggregate throughput with an EWMA; step down when the aggregate stops scaling (or when segment retries climb, which is what a rate-limited edge does under fan-out).
- [x] **Mirror failover** — `mirrors: Vec<String>` on `Download`, try primary, fall back on 4xx/5xx/timeout, mark active mirror, "switch mirror" action. *(Top 5 #5 — engine: mirrors field + set_download_mirrors Tauri command; chunk-level retry through mirrors is follow-up)*
- [ ] **yt-dlp integration** (optional, identity-defining) — resolve direct media URL from page, gate behind Settings → Advanced toggle, "locate binary" file picker.
- [ ] **Post-processing hooks** — extract archives (`unrar` / `unzip` / `sevenz-rust`), move to category, run user-defined script (timeout, captured stdout/stderr), optional `clamscan` integration. Persist post-processing state so a crash mid-extract doesn't restart the whole 30 GB archive.
- [ ] **Mirror / server selection UI** — show "Tried: 3 servers, used: mirror-2.kernel.org" in row expanded panel, "force re-download from primary mirror" action.
- [ ] **Smart categories + per-category rules** — extension / URL regex / domain / content-type → category, `CategoryRule` table in SQLite, evaluate at `add_download` time, drag-reorder rules.
- [x] **Bandwidth scheduling** — time-based bandwidth caps ("18:00–24:00 → 100 MB/s, 00:00–09:00 → unlimited"), one more table + one `update_settings` line. *(`Settings.bandwidthSchedules` holds local-time windows `[start, end)` with a bytes/sec cap or unlimited; active windows override `speedLimitGlobal`, overlapping windows use the strictest cap, an active unlimited window overrides a base cap, and outside every window the base limit applies. The engine applies the effective rate at init, on settings/limit changes and on the 15 s schedule tick (`refresh_bandwidth_schedule`); the Schedule tab edits the windows and shows the current effective cap, and the Activity card marks a scheduled cap. The existing timed-download window now also uses local time. `test/schedule.test.mjs` mirrors the rules.)*

---

## Tier 3 — Power-user and prosumers

- [ ] **Headless / CLI interface** — `dm add <url>`, `dm ls --json`, `dm status` over a Unix socket / named pipe. Generalize the 9157 TCP listener. Stable JSON schema, `dm://` URL scheme.
- [ ] **Remote control (HTTP API)** — `dm serve --bind 127.0.0.1:8080`, REST + bearer token (auto-generated, stored in keyring). Reuse Tauri commands via thin axum layer.
- [ ] **CAPTCHA solving flow** — "browser hand-off" mode, opens URL in default browser, "I've solved it — retry" button. Optional anti-captcha service integration (user-supplied API key).
- [ ] **Site / host presets** — JSON files in `~/.config/DM/presets/` (or community repo) for site-specific extraction recipes. Extensible plugin model for yt-dlp integration.
- [ ] **Differential / delta updates** — store SHA-256 + mtime, skip download if `Last-Modified` / `ETag` matches.
- [x] **Download archive / history view** — surface the existing append-only `history` table as a History sidebar view with "re-download" button. *(Sidebar → Archive → History reads `history` newest-first via `Storage::list_history` + the `list_history` Tauri command (500-row page, capped at 5 000), showing filename, source, finish time, size, category and checksum badge; the search box filters filename/URL; "Again" queues the URL (or re-imports a `file://` entry) and switches to All. It reloads when a download completes while open; preview mode shows seeded entries.)*
- [ ] **Site-specific retry rules** — `site_rules: HashMap<String, SiteRule>` (concurrency, retry_backoff_ms, max_retries), match by host, wire into scheduler.

---

## Tier 4 — Polish, ecosystem, "feels mature"

- [ ] **Telemetry / diagnostics export** — "Report a bug" button: bundle session log + Settings + version + OS + last 50 events into a `.zip`, attach to GitHub issue template (clipboard URL) or save to disk.
- [ ] **Import / export settings** — JSON containing settings, categories, rules, schedule, proxy, speed limits, post-process commands. Even just `settings` + `categories` tables.
- [ ] **Auto-update** — `tauri-plugin-updater` against GitHub Releases JSON. Single feature that determines whether users stay on v0.1 forever or upgrade.
- [ ] **Internationalization** — `svelte-i18n` + `locales/` folder. Non-English users are a majority of the addressable market.
- [x] **Accessibility audit** — `aria-rowcount`/`rowindex`, `aria-busy` on live region, focus traps in modals, full keyboard nav, drag-reorder keyboard alternative (Alt+↑/↓). *(The queue is an interactive list, so it uses `role="list"`/`listitem` with `aria-setsize`/`aria-posinset` — the list equivalent of rowcount/rowindex, which ARIA only defines for tables/grids. The Activity summary is a polite `role="status"` live region that is `aria-busy` while transfers run. `focusTrap` skips `tabindex="-1"` and `inert`/`aria-hidden` subtrees and recovers orphaned focus. The command palette uses `aria-activedescendant`; AuthSheet tabs use roving `tabindex` plus Arrow/Home/End; Alt+↑/↓ reorders from anywhere in a row (except text fields) and announces the new position.)*
- [ ] **Conflict resolution for batch / multi-source downloads** — detect same target path, surface prompt, "first writer wins, second writer pauses with a clear error".
- [x] **Real testing of the hard paths**
  - [x] `Range:`-unfriendly server (returns 416) → asserts open-ended path *(`tests/proxy_strict_range.rs::proxy_416_triggers_fallback_to_plain_get`.)*
  - [x] Chunk layout with a partially-completed chunk on resume *(`tests/integration.rs::resume_after_crash_finishes_with_correct_bytes`, plus `resume_with_a_partially_completed_middle_chunk_skips_covered_work` for skipped full chunks + a resumed middle chunk.)*
  - [x] 10 GB-scale download in chunks (slow CI, once) *(`tests/large_download.rs`, `#[ignore]`d; default 10 GiB, `DM_LARGE_DOWNLOAD_BYTES` / `DM_LARGE_DOWNLOAD_DIR` overrides. The same path was smoke-verified at 64 MiB: 4 chunks, byte samples checked.)*
  - [x] Frontend `vitest` + `@testing-library/svelte` smoke tests for the bulk-selection state machine *(`src/lib/stores/ui.test.ts` covers select/toggle/range/select-all/prune; `SelectionBar.test.ts` and `DownloadCard.test.ts` render the bar/card and assert bulk action and select events. `test/setup-dom.ts` mocks `matchMedia`/rAF. `npm test` runs the Node tests and Vitest.)*
