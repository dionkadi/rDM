# AGENTS.md — DM Download Manager

Working contract for **AI coding agents and code contributors**. Read this before touching code. Product pitch, install, and usage live in [`README.md`](README.md) — never here.

## Documentation map — what lives where

| File | Audience | Owns |
|---|---|---|
| `README.md` | humans evaluating / using DM | product pitch, install, quick start, usage, releasing, contributing |
| `AGENTS.md` (this) | agents & contributors in the repo | exact commands, conventions, invariants, gotchas, verification |
| `docs/CODE_REVIEW.md`, `docs/EXTENSION_AUDIT.md`, `docs/FIX_VERIFICATION.md`, `docs/bench/BENCHMARK_REPORT.md` | anyone auditing code | dated audit / benchmark snapshots — the evidence behind past decisions, **not** the live contract |
| `CHANGELOG.md` / `RELEASE_NOTES.md` | users & maintainers | version history, bug narratives |
| `TODO.md` | contributors | roadmap by maturity tier |

Rules: a fact has **one canonical home**; the others link to it. User-facing prose (feature lists, install steps, screenshots, release instructions) is `README.md` only. Commands may appear in both files — verbatim command lines here, narrative there. Never duplicate a story (e.g. "why 0.4.2 broke X") outside `CHANGELOG.md`.

UI/UX has no separate design document. The live contract is `src/app.css` (tokens, glass materials, themes, accessibility branches) plus `src/lib/components/**` (interaction and layout).

## Moving parts

Tauri 2 shell (`src-tauri`) → UI-agnostic Rust engine (`crates/engine`) → Svelte 4 + TS + Vite SPA (`src/`), fed by an MV3 browser extension (`browser-extension/`) through `crates/native-host` and a local TCP/WebSocket bridge (`127.0.0.1:9157`). The user-level picture is the diagram in `README.md`.

## Repo map (non-obvious only)

- **Cargo workspace at repo root** unifies `target/` — the release binary is `target/release/dm-tauri`, not `src-tauri/target/...`.
- **`browser-extension/manifest.json` is the Firefox 109+ template.** Chromium manifests are derived at package time (`browser-extension/scripts/package.sh` / `dev-unpacked.sh`). Loading the repo folder in Chrome yields **no background context at all** — always ship/load the derived build.
- **A production binary needs the `custom-protocol` feature.** `tauri`'s build script derives dev mode from it (`let dev = !has_feature("custom-protocol")` → `cargo:dev`, read by `tauri-build::is_dev()`), so a plain `cargo build --release -p dm-tauri` produces a **dev-configured** binary that loads `devUrl` (`localhost:5173`) and never reads `dist/` — it dies on "Could not connect to localhost" without a Vite server. Use `npm run tauri build`, or `cargo build --release -p dm-tauri --features tauri/custom-protocol`.
- `.taurignore` (root) keeps the Tauri CLI file-walker from EMFILE-panicking on `target/` + `node_modules/`. Keep those patterns.
- Gitignored scratch: `.pi/`, `coredump/`, `dist/`, `images/`, `target/`, plus `.Trash-0/`, `.workbuddy/`, `*.log`. Never commit from them.
- Tauri identifier is **`com.dm.downloadmanager`** (the old `com.dm.app` collided with `.app` on macOS). Do not change without updating the macOS bundle name.

## Commands (verbatim)

```bash
# Frontend
npm install
npm run dev            # Vite on http://localhost:5173 (Tauri expects this exact URL)
npm run build          # → dist/
npm run check          # svelte-check — must be 0 errors / 0 warnings
npm test               # vitest (jsdom): store/component + URL/history/schedule util tests

# Engine tests (unit + integration + HLS/DASH)
cargo test -p dm-engine
cargo test -p dm-engine --test integration remove_while_downloading   # CI gate for the remove/cancel race
cargo test -p dm-engine --test large_download -- --ignored            # 10 GiB slow test; DM_LARGE_DOWNLOAD_BYTES=67108864 for a smoke run

# Full build (frontend bundle + embedded assets + installers)
npm run tauri build   # → target/release/dm-tauri and target/release/bundle/*

# Release body / version bump (docs first — the bump verifies both files)
node scripts/changelog-section.mjs --self-test
node scripts/changelog-section.mjs v<version>    # exactly what release.yml publishes
./scripts/release.sh <version>                   # bumps every manifest, tags v<version>

# Extension regression suite (no npm install needed)
cd browser-extension && node --test test/*.test.mjs    # + node test/mutation-check.mjs (must catch all)

# Lint the CSS-var surface (silent-failure guard)
node scripts/check-css-vars.mjs

# Probe the WebSocket listener without the GUI (dev only, port 9158)
# src-tauri/probe-listener/ — excluded from the workspace, never ships
```

**Before claiming done:** `npm run check` clean, `npm test` green, `cargo test -p dm-engine` green, and — if you touched extension code — `node --test test/*.test.mjs` green. If you fixed an extension bug, add **both** a regression test and a mutation in `test/mutation-check.mjs`.

## Engine architecture (compressed)

`crates/engine` has **zero Tauri deps**. Read `manager.rs::run_download` + `task.rs` together when behaviour is unclear.

- **`Spawner` injection** — the engine never calls `tokio::spawn` directly. Tauri commands run on non-Tokio workers; always construct the manager with `with_settings_and_spawner()` (see `src-tauri/src/main.rs::setup`). The default constructor only works inside a Tokio runtime.
- `DownloadManager` (cheap `Arc` clone) owns the tasks; each run shares a `RunContext` (scheduler, global limiter, storage, event sink, global proxy, connection cap). The **spawner lives on the manager, not in `RunContext`**.
- `DownloadScheduler`: global slot semaphore + per-download connection cap. `CombinedLimiter`: global + per-download token buckets, more-restrictive wins. `0` rate = unlimited.
- `DownloadControl`: `AtomicBool` pause/cancel + `Notify`; `remove()` sets a `removed` flag (see invariant 2).
- Status lifecycle: `Queued → Connecting → Downloading → (Paused ⇄ Queued) | Completed | Error | Canceled`; `Scheduled` parks outside the schedule window (15 s ticker in `manager.rs`). `pause()`/`resume()` clear stale `d.error`.
- Events: `DownloadEvent` → `FrontendEvent` 1:1 on channel **`download-event`** as `{ kind: "added"|"progress"|"statusChanged"|"completed"|"error"|"removed", download }` (`removed` carries only `{ id }`), **plus `kind: "captured"`** (`CapturedUrl`: `source`, `url`, `pair_second?`, `suggested_filename`, `default_save_dir`, `referer?`, `user_agent?`, `meta_title?`, `nonce`) which the native-host TCP listener emits independently of any download. Frontend merges in `stores/downloads.ts`: engine kinds apply directly, `captured` enqueues into `captureQueue` and opens the capture dialog — `add_download` runs only after the user confirms.
- Persistence (`storage.rs`, rusqlite **bundled**): tables `downloads`, `history`, `categories`, `settings`. The `status` column holds **JSON-serialized** `DownloadStatus` (`"completed"` with quotes) — compare with `status_as_json`, never a bare SQL string. `Storage::delete_download` is the hard-remove path used by `DownloadManager::remove()`.
- Proxy precedence: per-download `Download.proxy` → global `Settings.effective_proxy_url()` (`None | System | Manual`). `set_global_proxy` is the cheap update path.
- **Schedule / bandwidth windows**: both the timed-download window (`in_schedule_window_local`) and `Settings.bandwidth_schedules` are **local time**. Effective global cap = the strictest cap among active bandwidth windows (`None` = unlimited if all active windows are unlimited), or `speed_limit_global` when no window is active. `DownloadManager::refresh_bandwidth_schedule` pushes it into the shared global bucket at init, on settings/limit changes and on the 15 s schedule tick; per-download caps still apply through `CombinedLimiter`. Settings JSON defaults the new field to empty (`#[serde(default)]`).
- **HLS** (`hls.rs` + `task::run_hls_download`): a `.m3u8` is a playlist, never the payload. One master hop to the highest-bandwidth variant; segments fetched concurrently but appended in order; per-segment AES-128; optional ffmpeg remux. Fetch concurrency adapts via `ConcurrencyController` in `task.rs`: baseline at N=1 for up to 6 segments, one fan-out comparison window, scaling-EWMA step-down with a retry penalty (short playlists and `connections_per_download = 1` keep the fixed concurrency). A master with a separate audio rendition (`EXT-X-MEDIA:TYPE=AUDIO` with a URI) downloads both playlists and muxes them into one MP4 with ffmpeg. Refused with a reason: live playlists, SAMPLE-AES/DRM, encrypted fMP4 init. Naming at add time: `.m3u8` → `.ts` (`Download::normalize_media()`), fMP4 → `.mp4`, remux retargets the row. Resume is **per segment** via `<save_path>.part.hls.json` (honoured only when URL + first segment + count still match).
- **DASH** (`dash.rs` + `task::run_dash_download`): a `.mpd` is a manifest, never the payload. Parses `SegmentTemplate` (`$Number$`/`$Time$`/`SegmentTimeline`), `SegmentList`/`mediaRange`, `SegmentBase` and `BaseURL`; selects the best video and audio representations; fetches segments with the shared HLS downloader (same retry/limiter/resume sidecar) and merges video+audio via ffmpeg. `ContentProtection` (DRM) is refused with the scheme in the message. Naming at add time: `.mpd` → `.mp4`.
- **Media merging** (`media.rs`): DASH video+audio halves and HLS separate audio. `remux()` is `ffmpeg -c copy` with order-independent `-map`, output verified via ffprobe (≥1 video **and** ≥1 audio) or it is deleted and refused; `remux_to()` does the same into an explicit output path for the manifest downloaders. `.ts` segments are never paired. Output name avoids inputs (`<stem>.merged.<ext>` on collision), `.mp4` first then `.mkv` fallback, `kill_on_drop(true)` for the 15-min timeout. ffmpeg is looked up on `PATH`, never bundled. A successful merge calls `set_output_file()` so the row follows the file.
- **Local file import**: a `file://` URL is a file dropped from another app. `add_local_files` (Tauri) resolves `file://` URLs or absolute paths, suffixes collisions (`name (n).ext`) and queues a row; `task::run_local_copy` copies the source into the download folder with the same `.part` + atomic-rename, pause/cancel, limiter, progress persistence, checksum and history contracts as HTTP. A local `.m3u8`/`.mpd` is copied verbatim (`Download::normalize_media` never marks a `file://` row as a manifest).
- **History**: the append-only `history` table is written on completion (HTTP, manifest, local import). `Storage::list_history(limit, offset)` + the `list_history` Tauri command read it newest-first (page capped at 5 000). The sidebar's Archive → History view is `activeFilter === "history"` (not a filter over downloads) and re-downloads via `addDownloadFromUrl` (HTTP) or `addLocalFilesFromPaths` (`file://`). Loading from a reactive statement is deferred with `queueMicrotask` — a store write made synchronously inside Svelte's update pass loses its dirty bits.

## Invariants — do not break

1. **Nothing is taken from the browser unless DM received it.** `onCreated` forwards **first** and only calls `takeOverChromeDownload()` when `send()` returned `true`. Undeliverable clicks fall back to `chrome.downloads.download()` with `ignoredUrls` ping-pong suppression and `safeFilename()`; the content script fails **open** (browser downloads when in doubt). Browser-side cleanup uses `downloads.removeFile()` only when the item is **not** `complete`.
2. **`remove()` must not emit `StatusChanged(canceled)`.** It calls `control.remove()` (not `cancel()`), drops the entry, `Storage::delete_download(id)`, emits only `Removed(id)`. The in-flight worker's finalize + progress flushes also bail on the `removed` flag — otherwise the UPSERT resurrects the row and the frontend shows a "canceled ghost". Pinned by `cargo test -p dm-engine --test integration remove_while_downloading` (the lib test `remove_does_not_emit_canceled_status_change` alone is **not** sufficient — it has no worker).
3. **The WS reader reassembles fragmented frames.** `src-tauri/src/ws.rs::read_text_frame` joins RFC 6455 continuation frames (interleaved ping/pong tolerated, 1 MiB cap) — don't reject a no-FIN text frame as "unsupported": a long grab payload used to be dropped wholesale, which looked exactly like DM being down.
4. **Content script is opt-in only.** `type: "media"` messages are **dropped on the floor** in `background.js`; only `type: "grab"` (popup button) is accepted. No auto-scrape, no `MutationObserver` re-scan. If auto-grab ever returns it must be behind an explicit user preference.
5. **`chrome.downloads.onCreated` listener registers synchronously at top level**, filtered by `dmInstallTime` recorded only on `onInstalled({reason:"install"})`. `state.installTimeMs === 0` means "not read yet" — forward nothing until `loadInstallTime()` resolves (never substitute boot time). Chrome also **re-fires `onCreated` at browser startup with download-history entries** (history sync / shelf restore), so `shouldForwardDownload` additionally drops non-http(s) URLs, items older than `FRESH_WINDOW_MS` (60 s — a replay carries its original `startTime`), and finished items older than `FINISHED_GRACE_MS` (15 s); every drop is logged via `console.info` so a flood's origin is diagnosable.
6. **Transparent decompression stays off** (`.gzip(false).brotli(false).deflate(false)`). Some mirrors lie about `Content-Encoding`; the engine saves wire bytes verbatim. Always use `build_client`/`build_probe_client` (custom UA — bare `reqwest/x.y.z` gets 403'd by CDNs).
7. **Open-ended transfers** (`end == u64::MAX`, no `Content-Length`): send a plain GET with **no `Range:` header** (proxies 416 on ranges they can't satisfy), truncate the file, stream from 0. Not resumable across restarts. Auto-complete requires `downloaded >= OPEN_ENDED_MIN_BYTES` (1 KB) — below that it is `Error: open-ended transfer truncated at N B`. `ChunkState::size()` returns `u64::MAX` (no overflow in `remaining()`).
8. **Progress persists mid-transfer**: the aggregator flushes SQLite every `PROGRESS_FLUSH_INTERVAL` (1 s) / `PROGRESS_FLUSH_BYTES` (1 MiB) + once at stream end. Without this, "starts at 7% instead of 30%" is the default behaviour.
9. **Event/serialisation order** when adding fields: `crates/engine/src/model.rs` → `storage.rs` → `src-tauri/src/events.rs` → `src/lib/types.ts` → `src/lib/api.ts` → UI. Settings fields get `#[serde(default)]` so old rows load.
10. **CSS custom properties must all resolve.** An undefined `var()` silently drops the whole declaration. Theme values live in `:root` and `[data-theme="light"]` in `src/app.css`; shared material and control tokens live in the theme-agnostic `:root`. Do not introduce an alias inside only one theme block. `scripts/check-css-vars.mjs` is the gate.
11. **`window.__playinfo__`-style page expandos are invisible to content scripts** (isolated world). Firefox needs `window.wrappedJSObject` (`pageGlobal()`). Cross-frame media is observed in `background.js` via an **observational** `webRequest.onHeadersReceived` (never `webRequestBlocking`), bounded per-tab log persisted to `chrome.storage.session`.
12. **Resource-timing buffer keeps the OLDEST entries.** Hence `content.js` runs at `document_start`, mirrors into a 400-entry ring via `PerformanceObserver`, and calls `clearResourceTimings()` in the callback.
13. **Modal scroll containment is idempotent, not reference-counted.** `App.svelte`'s `setBodyScrollLocked(locked)` is driven by a level-triggered `$:` on `anyModalOpen` (settings, command palette, capture queue, auth target): it returns early when `locked === scrollLocked` and otherwise sets `overflow: hidden !important` on `<html>`+`<body>`; `onDestroy` unlocks. A counter double-counts here — the reactive statement re-runs on every relevant store change, so the palette's "Open settings" path (settings opens while the palette is still up) increments twice and leaves the page frozen after both close. The same flag drives `inert` on the app shell. Every scrollable region inside a fixed panel declares `overscroll-behavior: contain`. New modal panels must join the same reactive condition.

## Gotchas (symptom → cause → rule)

- **"Spawn failed" / "no reactor running"** → a path that spawns was reached off the Tokio runtime; route through the injected `Spawner`.
- **"error decoding response body" / "Invalid gzip header"** → server lying about `Content-Encoding`. Don't re-enable transparent decompression.
- **403 from Tuna/kernel.org/sourceforge** → call site bypassed `build_client`; route through the engine helpers.
- **"Remove" not surviving restart** → `Storage::delete_download` isn't called from `DownloadManager::remove`.
- **Style/border/hover mysteriously missing** → undefined CSS custom property (silent). Run `node scripts/check-css-vars.mjs`.
- **Progress resets after hard kill** → aggregator `PROGRESS_FLUSH_*` missing; only that block persists `downloaded` mid-transfer.
- **Resume math**: workers use `chunk.resume_offset() = start + downloaded`; a fully-covered chunk (`remaining() == 0`) is **skipped**, never given a malformed `bytes=N-N-1` range.
- **Row stuck on "Connecting" during HLS** → the HLS branch must set `Downloading` itself; `run_download` returns before its own transition.
- **HLS progress jumps / reads 0 B/s** → `downloaded` must be on-disk **+ live** (`AtomicU64` for in-flight fetches).
- **`fmtBytes`** is unit-aware to `YB` (`≥1024 YB` past that); open-ended chunks render `879 B · unknown total`, never the `u64::MAX` sentinel. `DownloadCard` detects non-finite `chunk.end`.
- **Tray/indicator link failure on Linux** → the `libayatana-appindicator3` dev files are missing at build time. Install the distro package (`libayatana-appindicator3-dev` on Debian/Ubuntu, `libayatana-appindicator-gtk3-devel` on Fedora) — this is the *loud* version; at runtime Tauri only logs tray failures.
- **`cargo build --release` succeeds but the window stays blank / says "Could not connect to localhost"** → the binary was built without the `custom-protocol` feature, so it is dev-configured and loading `devUrl`. Build with `npm run tauri build` (or add `--features tauri/custom-protocol`).
- **A floating menu lands in the wrong place** → `SelectMenu` / `ActionMenu` reuse `utils/popover.ts`; they portal to `<body>` because a `backdrop-filter` ancestor would otherwise become the containing block. Check the trigger binding and portal/popover update before adding one-off coordinates.
- **Scheduler tests time out** → they deliberately use `tokio::time::timeout(100ms, ...)` to assert blocked acquires. Don't widen without understanding the intent.
- **`reconnecting` ≠ connected.** A WS drop *after* a live socket sets `state.reconnecting` (popup shows "↻ DM host reconnecting…" and clears the failure detail); a socket that never connected this session stays a hard failure. Never read a 1006 drop as "DM host not running".
- **Extension "won't connect" (WS close 1006 is undecidable)** → layer it: (1) `node browser-extension/scripts/check-host.mjs` distinguishes `refused` / `unreachable` / `no-response` (pre-0.4.2 app: line-JSON listener) / `http-error` / `bad-accept` / `ok` (plus `error` for unexpected failures); (2) popup error `Receiving end does not exist` = **no background worker** (repo folder loaded in Chrome — build with `browser-extension/scripts/dev-unpacked.sh`); (3) to test without the GUI use `src-tauri/probe-listener/` (real `ws.rs`, port 9158).
- **"I pulled the fix but it's still broken"** → MV3 service worker doesn't reload from disk; click **Reload** on the extension card (check "Inspect views" shows the new source).
- **Firefox media links do nothing** → `nativeMessaging` permission missing (it was dropped for a whole release in 0.4.2): `connectNative is not a function` **and** the click was already `preventDefault()`ed. `node --test test/*.test.mjs` catches this.
- **A download vanished from `chrome://downloads`** → cancelled a browser download DM never received. See invariant 1; mutation `P0-3` reproduces it.
- **`browser-extension/scripts/*.mjs` do nothing on a symlinked checkout** → `import.meta.url === process.argv[1]` fails when `pwd` is logical. Always `isMainModule()` from `browser-extension/scripts/lib/is-main.mjs` (root `scripts/changelog-section.mjs` inlines the same check); `browser-extension/test/manifest.test.mjs` runs the tooling through a symlink to keep it that way.
- **Captures must notify** (desktop notification + in-app toast) — skipped only when `document.hasFocus()`, and that focus test lives in the event listener (`stores/downloads.ts`), not the dialog.
- **`Storage::load_active` must derive both sides of the comparison from the same serializer** — a SQL literal `'completed'` never matches the JSON `"completed"` (historical bug: every finished row came back active and got stuck `Queued`).

## Extension curation contract ("Grab page media")

`collectMedia(hints)` scans in descending trust: media elements (`currentSrc` → `.src` → raw attribute; run through `absoluteUrl()` — relative `src` is real) → HLS/DASH hints + downloadable `<a>` → Open Graph video → same-origin iframes' DOM **and their `performance` timeline** → top-frame resource timing → background `webRequest` hints (newest first). `add()` drops non-http(s) (`blob:`/`data:`), pathname-only HTML docs, duplicates.

Curation is one logical download, in priority order: `.m4s` pair (range stripped, signing params kept) → direct file → manifest → lone segment. Episode grouping may **reorder/prefer but never empty the set** (`dominantCid()` votes only among held bases; empty intersection falls back to all; unparseable cid bases are kept).

Empty results return `diag` + `note` from the content script; `background.js` maps them to a machine `reason` (`no_content_script` / `player_without_url` / `filtered_out` / `no_media_observed`) — keep those reasons distinguishable; never flatten to "no media found".

When the scan finds **several** assets, `collectMedia` also returns `choices` — every distinct asset (`urls`, `kind` one of `pair`/`file`/`manifest`/`segment`, `duration` in seconds or `null`, `host`). The service worker's grab handler (`background.js` `handleGrab`) then replies `reason: "picker"` with the choices and sends **nothing** to DM; the popup lists the choices and the user's pick returns as a `grab-choice` message, which re-validates every URL against the page's own scan (`bad_picker` on a foreign URL, `stale_picker` after the tab navigated) before forwarding a `capture`. Pairing follows the **pick**, not the curated guess (`pair` only with exactly two URLs) — a lone file must never arrive as half of a pair. The grab context is cached per tab and dropped on navigation/remove.

## Shell & frontend quick rules

- `main.rs`: `logging::init()` **first** (per-session log under `XDG_DATA_HOME`, `LogGuard.path()` for bug reports), then builder + plugins (`clipboard-manager`, `notification`, `autostart`, `opener`), then `setup()` (storage → manager → event sink → manage → native-host TCP `127.0.0.1:9157` → schedule loop). Tray failures are logged, not fatal.
- `commands.rs` is the whole frontend-facing command surface; add there + `invoke_handler!` + `lib/api.ts` wrapper + `lib/types.ts` mirror + capabilities if a plugin permission is needed.
- Frontend stores are **not** persistent — rehydrate from `get_settings()` / `list_downloads()`. `$theme` (`dark|light|system`) persists to `localStorage["dm-theme"]`; `<html data-theme>` is set pre-paint by an inline script in `index.html`.
- Progress event throttle: engine 150 ms, frontend speed tick 1 Hz — both load-bearing for UI perf.
- UX work: start with `src/app.css` and the component being changed; keep both themes and the reduced-motion / reduced-transparency / increased-contrast branches intact.

### UI/UX implementation (Liquid Glass)

- **One visual source:** `src/app.css` owns the dark/light token sets, `.glass-panel` / `.glass-card` / `.glass-popover` / `.glass-strong` materials, shared `.btn` / `.input` / `.pill` / `.switch` controls, focus rings and system accessibility preferences.
- **Type scale:** `src/app.css` defines the single `--text-*` ladder (`--text-2xs` 11px up to `--text-display` 26–32px). Components reference those tokens instead of raw `font-size: Npx` values; the smallest text is 11px. Heading sizes are h1 24px / h2 20px / h3 15px and weights use 500/600 only.
- **Glass layers:** every `.glass-*` surface is a backdrop lens + directional sheen + masked specular rim (`::before`) + pointer-driven caustic/refraction (`::after`). `src/lib/utils/glassLight.ts` feeds `--glass-x` / `--glass-y` from one delegated pointer listener (rAF-throttled, skipped under `prefers-reduced-transparency`). Keep new surfaces on the shared `.glass-*` classes and do not give them their own `::before` / `::after` layers.
- **Composition:** `App.svelte` owns the shell, drag/drop, shortcuts and modal orchestration. Main pieces are `Sidebar`, `TopBar`, `AddComposer`, `ActivityCard`, `DownloadCard`, `SelectionBar`, `EmptyState`; overlays are `SettingsSheet`, `CommandPalette`, `CaptureSheet`, `AuthSheet`, `ToastStack`.
- **No native selects inside glass:** `SelectMenu` and `ActionMenu` are custom, portal to `<body>`, and use `utils/popover.ts` fixed positioning. `SelectMenu` uses a combobox pattern and keeps focus on its trigger; `ActionMenu` focuses its first item. New pickers should use these.
- **Queue accessibility:** the download queue is a `role="list"` with `role="listitem"` rows carrying `aria-setsize`/`aria-posinset` (ARIA has no `aria-rowcount`/`rowindex` for lists). `App.svelte`'s global keydown implements Alt+↑/↓ reorder from anywhere in the focused row and announces the new position in a hidden `role="status"` region. The Activity summary is the polite live region with `aria-busy` while transfers run.
- **Modal mechanics:** sheets use `use:focusTrap`, the `materialize` transition (or reduced-motion fade), and a `.scrim`; App toggles `inert` on the shell and the idempotent body lock through `anyModalOpen`. Fixed scroll regions use `overscroll-behavior: contain`.
- **Preview mode:** `npm run dev` seeds `src/lib/demo.ts` and an in-memory `previewSettings()` in `stores/settings.ts`, so the full UI (including settings and bridge states) is exercisable without Tauri. Preview data must never be persisted.
- **Verify visually:** `npm run check`, `node scripts/check-css-vars.mjs`, `npm run build`, then inspect both themes at desktop and narrow widths (settings, capture/auth, command palette, selection bar and the extension popup).

## When you're stuck

1. Engine behaviour → `manager.rs::run_download` + `task.rs` together.
2. Serialisation mismatch → `model.rs` → `events.rs` → `types.ts` → `api.ts`.
3. Extension transport → `scripts/check-host.mjs` first, popup error text second, never guess from close code 1006.
4. Mystery CSS → `scripts/check-css-vars.mjs`, then the theme-agnostic shared token block in `app.css`.
