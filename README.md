# DM — Download Manager

A cross-platform, IDM-style download manager built with **Tauri 2 (Rust + WebView)** and a **Svelte 4 + TypeScript** SPA frontend. Resumable, segmented, rate-limited downloads with a native browser-extension bridge.

## Highlights

- **Segmented / resumable downloads** — HTTP Range requests, up to 8 connections per file (configurable), automatic resume across restarts.
- **Global + per-download speed caps** — token-bucket rate limiting (more-restrictive bucket wins).
- **HLS / DASH media grabbing** — a grabbed `.m3u8` or `.mpd` downloads as the video it points to (variant/representation selection, adaptive segment concurrency, per-segment AES-128, SegmentTemplate/SegmentList/SegmentBase, optional ffmpeg remux). Separate video+audio tracks (DASH representations or an HLS audio rendition) are muxed into one playable file (ffmpeg, ffprobe-verified); DRM and SAMPLE-AES are refused with a reason.
- **Checksum verification** — MD5 / SHA-1 / SHA-256 / SHA-512, with tool-compatible digest spellings (`md5sum`, `.sha256` listings, …).
- **IDM-style capture confirmation** — every browser capture lands in a dialog (filename, save dir, page Referer / User-Agent prefilled); nothing downloads until you confirm.
- **Schedule window & bandwidth schedule** — park downloads outside the configured local-time window; override the global speed cap in time-of-day windows (e.g. 18:00–24:00 → 100 MB/s, 00:00–09:00 → unlimited).
- **Categories** — auto-route by extension (Videos, Music, Documents, …) into per-category folders.
- **Browser integration** — MV3 extension grabs media URLs from pages and hands them to DM.
- **Native messaging shim** — separate `dm-native-host` binary, no Tauri runtime required.
- **System tray** with show / hide / quit; clipboard URL monitor; drag-and-drop; launch at login.
- **Bulk select & actions**, keyboard reorder (Alt+↑/↓), mirror failover, per-download auth/cookie import.
- **History view** — completed downloads stay in the sidebar archive with a "download again" button; dropping a local file imports it into the download folder.
- **SQLite persistence** (bundled, no system dep) of downloads, history, categories, settings.
- **Cross-platform** — Linux, macOS, Windows. A single ~26 MB Linux binary linking to `webkit2gtk-4.1`.

## Documentation map

| Document | For | Contents |
|---|---|---|
| **README.md** (this) | users & evaluators | what DM is, install, quick start, usage, releasing |
| **[AGENTS.md](AGENTS.md)** | contributors & coding agents | exact commands, conventions, invariants, gotchas, verification |
| **[CHANGELOG.md](CHANGELOG.md)** | everyone | version history and bug narratives |
| **[TODO.md](TODO.md)** | contributors | roadmap by maturity tier |

`AGENTS.md` owns the full documentation map, including the dated audit snapshots (`docs/CODE_REVIEW.md`, `docs/EXTENSION_AUDIT.md`, `docs/FIX_VERIFICATION.md`, `docs/bench/BENCHMARK_REPORT.md`).

Boundary rule: a fact has one canonical home — user-facing prose (features, install, usage, releasing) lives here; working-contract material (commands, invariants, gotchas) lives in AGENTS.md. Commands may appear in both, verbatim in AGENTS.md and narrative here.

## Architecture at a glance

```
                  ┌─────────────────────┐
   Browser ─────► │  MV3 extension      │
   (media URLs)   │  (background.js)    │
                  └──────────┬──────────┘
                             │ Chromium: ws://127.0.0.1:9157
                             │ Firefox:  connectNative (stdio)
                             ▼
                  ┌─────────────────────┐
                  │ dm-native-host bin  │  stdio ↔ 4-byte-LE frames
                  │ (extract_media_urls │
                  │  → forward_url)     │
                  └──────────┬──────────┘
                             │ TCP 127.0.0.1:9157  (newline-JSON)
                             ▼
   ┌──────────────────────────────────────────────┐
   │ src-tauri (Tauri 2 shell)                    │
   │   • commands.rs → DownloadManager            │
   │   • events.rs   → "download-event" channel   │
   │   • native-host listener → `Captured` event  │
   │     → CaptureSheet (confirm) → add_download  │
   │   • tray.rs     → system tray (best-effort)  │
   └──────────────────────┬───────────────────────┘
                          │ uses
                          ▼
   ┌──────────────────────────────────────────────┐
   │ crates/engine (UI-agnostic, no Tauri)        │
   │  DownloadManager / Scheduler / Limiter /     │
   │  Control / Protocol / Chunk / HLS / DASH /   │
   │  Media /                                     │
   │  Storage (rusqlite bundled) / Config         │
   └──────────────────────────────────────────────┘
                          ▲
                          │ Tauri events (camelCase JSON)
                          │
   ┌──────────────────────────────────────────────┐
   │ src/  Svelte 4 + TS + Vite SPA               │
   │   App.svelte → stores → components           │
   │   (lib/api.ts wraps invoke("...") commands)  │
   └──────────────────────────────────────────────┘
```

Engine internals, event shapes, and invariants live in [`AGENTS.md`](AGENTS.md).

## Quick start

### Prerequisites

- **Rust** stable (1.74+ recommended; edition 2021).
- **Node.js 18+** and **npm**.
- **Tauri 2 system deps** for your platform — see <https://tauri.app/start/prerequisites/>. On Linux the Tauri-specific ones are `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev` and `patchelf`; `.github/workflows/release.yml` lists the full set including the C toolchain.

### Run the frontend alone (demo mode, no Rust)

```bash
npm install
npm run dev      # http://localhost:5173
```

Demo mode simulates progress locally and seeds history/settings, so you can exercise the layout, filters, command palette, settings, history and bandwidth schedule without the engine.

### Run the full app

```bash
npm run tauri dev      # dev: Vite on :5173 + the Tauri shell (hot reload)
npm run tauri build    # release: embeds dist/, writes installers to target/release/bundle/
```

The first build is slow (Tauri webview bindings + engine + native host); later builds are incremental.

### Run tests

```bash
cargo test -p dm-engine        # engine unit + integration + HLS/DASH suites
npm run check                  # svelte-check (0 errors / 0 warnings)
npm test                       # vitest: store/component/util tests (jsdom)
node scripts/check-css-vars.mjs
cd browser-extension && node --test test/*.test.mjs
```

The engine integration suite spins up an in-process HTTP/1.1 server with `Range` support and drives the real `DownloadManager` end-to-end.

Optional slow path (writes a multi-GiB file; ignored by default):

```bash
cargo test -p dm-engine --test large_download -- --ignored --nocapture
# smoke it with a smaller file / scratch disk:
DM_LARGE_DOWNLOAD_BYTES=67108864 DM_LARGE_DOWNLOAD_DIR=/path/to/scratch \
  cargo test -p dm-engine --test large_download -- --ignored --nocapture
```

### Build a release binary

```bash
npm run tauri build

ls target/release/dm-tauri    # ~26 MB, dynamically links webkit2gtk-4.1
ls target/release/bundle/     # .deb/.rpm/.AppImage · .msi/.exe · .dmg
```

> A plain `cargo build --release -p dm-tauri` is **not** a production binary:
> without the `custom-protocol` feature Tauri builds in dev mode and the window
> loads `http://localhost:5173` instead of the embedded `dist/`. `npm run tauri
> build` passes the feature for you.

The Cargo workspace at the repo root unifies `target/`, so the binary lives at **`target/release/dm-tauri`**.

## Releasing

Tagged commits ship ready-to-install binaries for all three OSes plus the browser extension, attached to a GitHub Release (pipeline: [`.github/workflows/release.yml`](.github/workflows/release.yml)).

```bash
# 1. Bump versions in lockstep, commit, create an annotated tag.
./scripts/release.sh 0.9.0
# → edits package.json, tauri.conf.json, every Cargo.toml, manifest.json
# → regenerates Cargo.lock, commits the bump, creates tag v0.9.0
#   (--no-tag leaves the commit/tag to you)

# 2. Push — the release workflow picks up the tag.
git push origin main --follow-tags
```

- The GitHub release body is generated by `scripts/changelog-section.mjs <tag>`: it prefers the matching `## [x.y.z]` section of **`RELEASE_NOTES.md`** and falls back to `CHANGELOG.md`. A tag whose version has neither fails the release, by design. `scripts/release.sh` additionally checks, via `scripts/changelog-section.mjs --require-notes <version>`, that a notes section exists before bumping, so a release can't silently publish the long history instead of the curated highlights.
- Tagging `v0.9.0-rc.1` produces a **pre-release** (same artifacts, yellow in the GitHub UI, excluded from `/releases/latest`).
- The workflow runs three desktop jobs (Linux `.deb`/`.rpm`/`.AppImage`, Windows `.msi`/`.exe`, macOS `.dmg`/`.app`) plus extension packaging (`.zip` for Chromium, `.xpi` for Firefox). The release is published as soon as the first job creates it (`releaseDraft: false`); the remaining artifacts attach to it.
- Both helpers are exercised in CI (`bash -n scripts/release.sh`, `node scripts/changelog-section.mjs --self-test`), and the parser runs again inside the tag workflow before the body is published.

### macOS: Gatekeeper workaround

The current build is **ad-hoc signed** (no Developer ID). On first launch macOS says *"DM" is damaged and can't be opened.* Fix: right-click `DM.app` → **Open** → confirm once; double-click works from then on. Permanent fix needs an Apple Developer ID and the `APPLE_*` secrets in `release.yml` (then `tauri-action` notarizes the `.dmg`).

### Pre-flight CI

Every push to `main` and every PR runs [`.github/workflows/ci.yml`](.github/workflows/ci.yml): `cargo check --all-targets`, the engine lib tests plus the ghost-row integration gate, `svelte-check`, `npm test` (Vitest), the production frontend build, the CSS-var lint, the release-notes extractor self-test, and the extension's manifest/syntax/regression checks.

### Local packaging (extension only)

```bash
./browser-extension/scripts/package.sh 0.9.0          # Linux/macOS
pwsh ./browser-extension/scripts/package.ps1 -Version 0.9.0   # Windows
```

Output: `browser-extension/dist/dm-grabber-<version>.zip` (Chromium) and `dm-grabber-<version>.xpi` (Firefox).

## Browser extension

`browser-extension/` is a Manifest V3 extension for Chromium browsers and Firefox 109+:

- a content script that finds media on a page (`<video>`, `<source>`, `<audio>`, `<a>`, HLS `*.m3u8`, DASH `manifest` hints) and, when you click a download-looking link, sends it to DM instead of the browser;
- a service worker that reaches the running app over `ws://127.0.0.1:9157/` (Chromium) or `com.app.dm.native` native messaging (Firefox);
- a popup with **Grab page media**, **Test host connection**, and two switches for what the extension is allowed to take over; when a page holds several media assets, **Grab page media** lists them all (kind, duration, host) and sends only the one you pick — nothing leaves the browser until you choose; a dropped connection shows "reconnecting…", not a false "host not running".

**Install (Chromium — no native binary, no host manifest):** start the DM app, unzip the released `dm-grabber-<version>.zip`, and load it unpacked from `chrome://extensions` → Developer mode → Load unpacked.

> Load the **`.zip`**, not the repo's `browser-extension/` folder: the repo manifest is the Firefox template, and Chrome ignores `background.scripts` under MV3 — the extension would have no background context at all.

**Install (Firefox):** build the host (`cargo build --release -p dm-native-host`), copy `browser-extension/com.app.dm.native.firefox.json` to `~/.mozilla/native-messaging-hosts/com.app.dm.native.json`, and edit its `"path"` to the built binary. Then install the `.xpi`. The extension ID is fixed (`dm-grabber@dm-project`).

Long version: [`browser-extension/INSTALL.md`](browser-extension/INSTALL.md). Invariants the extension must not break: [`AGENTS.md`](AGENTS.md).

## Project layout

```
DM/
├── AGENTS.md                  ← contributor/agent working guide
├── docs/                      ← code/extension audit snapshots and benchmark reports
├── Cargo.toml                 ← Cargo workspace (unifies target/)
├── package.json               ← Svelte + Vite frontend
├── src/                       ← Svelte frontend (App.svelte, lib/{api,types,stores,…})
├── src-tauri/                 ← Tauri shell (commands, events, tray, native-host listener)
├── crates/engine/             ← UI-agnostic core: manager, scheduler, limiter, chunk, storage…
├── crates/native-host/        ← stdio native-messaging shim
├── browser-extension/         ← MV3 extension (Chromium + Firefox)
├── scripts/                   ← release.sh (version bump), changelog-section.mjs, check-css-vars.mjs
└── .github/workflows/         ← ci.yml (pre-flight) + release.yml (tag → published release)
```

## Contributing

1. Read [`AGENTS.md`](AGENTS.md) — conventions, invariants, and the exact verification commands.
2. UX work: start with [`src/app.css`](src/app.css) and the component you're changing; keep both themes and the reduced-motion / reduced-transparency / increased-contrast branches intact.
3. Engine changes: extend the integration tests in `crates/engine/tests/` and mirror any new field end-to-end (Rust model → storage → Tauri events → TS types → UI).
4. Before pushing: `npm run check` (0 errors / 0 warnings), `npm test`, `cargo test -p dm-engine`, and — for extension changes — `node --test browser-extension/test/*.test.mjs`.

## License

No license file is present yet. Until one is added, treat this repository as **all rights reserved** by its authors.
