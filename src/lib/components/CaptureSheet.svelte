<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import type { CapturedUrl, Category } from "../types";
  import {
    addDownload,
    addPairedDownloads,
    armAutoMerge,
    captureQueue,
    popCapture,
    refreshDownloads,
  } from "../stores/downloads";
  import { loadSettings, settings } from "../stores/settings";
  import { showToast } from "../stores/ui";
  import { focusTrap } from "../utils/focusTrap";
  import { materialize } from "../utils/transitions";
  import { inert } from "../utils/inert";
  import { isUrl } from "../utils/formatters";
  import Icon from "./Icon.svelte";
  import SelectMenu from "./SelectMenu.svelte";

  const SOURCE_LABEL: Record<string, string> = {
    "browser-click": "Download from browser",
    "browser-save-as": "Save link from browser",
    "browser-grab": "Media from page",
    "native-host": "Browser extension",
    unknown: "Browser extension",
  };

  const CHECKSUM_ALGOS = [
    { value: "md5", label: "MD5" },
    { value: "sha1", label: "SHA-1" },
    { value: "sha256", label: "SHA-256" },
    { value: "sha512", label: "SHA-512" },
  ];

  let filename = "";
  let category = "";
  let speedLimit = "";
  let checksumAlgo = "sha256";
  let checksumExpected = "";
  let referer = "";
  let userAgent = "";
  let sendReferer = false;
  let sendUserAgent = false;
  let showAdvanced = false;
  let busy = false;
  let error = "";
  let initializedNonce: string | null = null;
  let categoryAppliedFor: string | null = null;
  let toastedNonce: string | null = null;

  $: current = $captureQueue[0] ?? null;
  $: resolvedSaveDir = current ? resolveSaveDir(category, $settings) : "";

  $: if (current && current.nonce !== initializedNonce) {
    initializedNonce = current.nonce;
    const ext = current.suggestedFilename.includes(".")
      ? (current.suggestedFilename.split(".").pop() || "bin").toLowerCase()
      : "bin";
    const title = current.metaTitle ? sanitizeTitle(current.metaTitle) : "";
    filename = title ? `${title}.${ext}` : current.suggestedFilename;
    category = autoSuggestCategory(current);
    speedLimit = "";
    checksumAlgo = "sha256";
    checksumExpected = "";
    referer = current.referer ?? "";
    userAgent = current.userAgent ?? "";
    sendReferer = !!(current.referer && current.referer.length > 0);
    sendUserAgent = !!(current.userAgent && current.userAgent.length > 0);
    showAdvanced = false;
    error = "";
    busy = false;
  }

  $: if (current && $settings && categoryAppliedFor !== current.nonce) {
    categoryAppliedFor = current.nonce;
    if (!category) category = autoSuggestCategory(current);
  }

  $: if (current && current.nonce !== toastedNonce) {
    toastedNonce = current.nonce;
    showToast({
      kind: "info",
      title: "New download ready",
      message: current.metaTitle || current.suggestedFilename || current.url,
      duration: 5000,
    });
  }

  $: categoryOptions = [
    {
      value: "",
      label: "Default location",
      hint: $settings?.defaultDirectory || "Global save folder",
    },
    ...($settings?.categories ?? []).map((c) => ({
      value: c.id,
      label: c.name,
      hint: c.directory || $settings?.defaultDirectory || "Default folder",
    })),
  ];

  function sanitizeTitle(t: string): string {
    return t
      .replace(/[\\/:*?"<>|\x00-\x1f]/g, " ")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, 120);
  }

  function autoSuggestCategory(c: CapturedUrl): string {
    if (!$settings) return "";
    const ext = c.suggestedFilename.split(".").pop()?.toLowerCase() ?? "";
    if (!ext) return "";
    for (const cat of $settings.categories) {
      if (Array.isArray(cat.extensions) && cat.extensions.map((e) => e.toLowerCase()).includes(ext)) {
        return cat.id;
      }
    }
    return "";
  }

  function resolveSaveDir(catId: string, s: typeof $settings): string {
    if (!s) return "";
    const fallback = typeof s.defaultDirectory === "string" ? s.defaultDirectory : String(s.defaultDirectory ?? "");
    if (!catId) return fallback;
    const cat = s.categories.find((c: Category) => c.id === catId);
    return cat?.directory || fallback;
  }

  function limitBytes(): number | null {
    const raw = speedLimit.trim();
    if (raw === "") return null;
    const mb = Number(raw);
    if (!Number.isFinite(mb) || mb < 0) throw new Error("Speed limit must be zero or a positive number of MB/s.");
    return mb === 0 ? null : Math.round(mb * 1024 * 1024);
  }

  async function confirm() {
    if (!current || busy) return;
    if (!isUrl(current.url)) {
      error = "The captured URL is not a valid http(s) address.";
      return;
    }
    if (!filename.trim()) {
      error = "Enter a filename for this download.";
      return;
    }
    let limit: number | null = null;
    try {
      limit = limitBytes();
    } catch (e) {
      error = String(e);
      return;
    }

    error = "";
    busy = true;
    try {
      const headers: Record<string, string> = {};
      if (sendReferer && referer.trim()) headers.Referer = referer.trim();
      if (sendUserAgent && userAgent.trim()) headers["User-Agent"] = userAgent.trim();
      const hdrs = Object.keys(headers).length > 0 ? headers : null;

      if (current.pairSecond) {
        const mergedName = filename.trim();
        const meta = {
          title: current.metaTitle ?? null,
          date: current.metaDate ?? null,
          artist: current.metaArtist ?? null,
        };
        const { firstId, secondId } = await addPairedDownloads({
          firstUrl: current.url,
          secondUrl: current.pairSecond,
          category: category || null,
          speedLimit: limit,
          headers: hdrs,
          meta,
        });
        armAutoMerge(firstId, secondId, mergedName, meta);
        showToast({
          kind: "success",
          title: "Video queued (2 parts)",
          message: `${mergedName} — parts merge automatically when both finish.`,
          duration: 6000,
        });
      } else {
        const checksum = checksumExpected.trim()
          ? { algorithm: checksumAlgo, expected: checksumExpected.trim() }
          : null;
        await addDownload({
          url: current.url,
          category: category || null,
          filename: filename.trim(),
          speedLimit: limit,
          checksum,
          headers: hdrs,
        });
        showToast({ kind: "success", title: "Download added", message: filename.trim() });
      }
      popCapture();
      await refreshDownloads();
    } catch (e) {
      error = String(e);
      showToast({ kind: "error", title: "Couldn't add download", message: String(e) });
    } finally {
      busy = false;
    }
  }

  function skip() {
    if (busy) return;
    popCapture();
  }

  function skipAll() {
    if (busy) return;
    captureQueue.set([]);
  }

  function onKeydown(e: KeyboardEvent) {
    if (!current) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      skip();
    } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      e.stopPropagation();
      void confirm();
    }
  }

  onMount(() => {
    if (!$settings) void loadSettings();
  });
</script>

<svelte:window on:keydown={onKeydown} />

{#if current}
  <div class="scrim" transition:fade={{ duration: 160 }} aria-hidden="true"></div>
  <section
    class="capture glass-strong"
    role="dialog"
    aria-modal="true"
    aria-labelledby="capture-title"
    use:focusTrap
    transition:materialize={{ y: 18, duration: 320 }}
  >
    <header class="head">
      <span class="source-icon"><Icon name="download" size={20} /></span>
      <div class="head-copy">
        <div class="title-row">
          <h2 id="capture-title">{SOURCE_LABEL[current.source] ?? "Browser extension"}</h2>
          {#if $captureQueue.length > 1}
            <span class="pill">+{$captureQueue.length - 1} queued</span>
          {/if}
        </div>
        <span class="source-url mono" title={current.url}>{current.url}</span>
        {#if current.pairSecond}
          <span class="pair-note">
            <Icon name="layers" size={14} />
            Video + audio pair. Both halves queue from this confirmation and merge when they finish.
          </span>
        {/if}
      </div>
    </header>

    <form class="body" on:submit|preventDefault={confirm}>
      <label class="field">
        <span class="field-label">{current.pairSecond ? "Merged filename" : "Filename"}</span>
        <input
          class="input filename-input"
          data-autofocus
          type="text"
          bind:value={filename}
          placeholder={current.pairSecond ? "merged-video.mp4" : "filename"}
          autocomplete="off"
          spellcheck="false"
          on:input={() => (error = "")}
        />
      </label>

      <div class="grid-2">
        <div class="field">
          <span class="field-label">Save category</span>
          <SelectMenu
            value={category}
            options={categoryOptions}
            ariaLabel="Save category"
            placeholder="Default location"
            on:change={(e) => (category = e.detail)}
          />
        </div>
        <div class="field">
          <span class="field-label">Save location</span>
          <div class="path-chip" title={resolvedSaveDir || "—"}>
            <Icon name="folder" size={15} />
            <span class="mono">{resolvedSaveDir || "—"}</span>
          </div>
        </div>
      </div>

      <button
        class="advanced-toggle"
        type="button"
        aria-expanded={showAdvanced}
        aria-controls="capture-advanced"
        on:click={() => (showAdvanced = !showAdvanced)}
      >
        <span><Icon name="sliders" size={15} /> More options</span>
        <span class="chevron" class:open={showAdvanced}><Icon name="chevron-down" size={15} /></span>
      </button>

      <div class="advanced-wrap" class:open={showAdvanced} id="capture-advanced">
        <div class="advanced-clip">
          <div class="advanced" use:inert={!showAdvanced} aria-hidden={!showAdvanced}>
            <div class="grid-2">
              <label class="field">
                <span class="field-label">Speed limit</span>
                <div class="unit-input">
                  <input
                    class="input compact numeric"
                    type="text"
                    inputmode="decimal"
                    bind:value={speedLimit}
                    placeholder="No limit"
                    on:input={() => (error = "")}
                  />
                  <span>MB/s</span>
                </div>
              </label>
              <div class="field">
                <span class="field-label">Checksum (optional)</span>
                <div class="checksum-row">
                  <SelectMenu
                    value={checksumAlgo}
                    options={CHECKSUM_ALGOS}
                    ariaLabel="Checksum algorithm"
                    size="sm"
                    on:change={(e) => (checksumAlgo = e.detail)}
                  />
                  <input
                    class="input compact"
                    type="text"
                    bind:value={checksumExpected}
                    placeholder="Expected hash"
                    autocomplete="off"
                    spellcheck="false"
                    disabled={!!current.pairSecond}
                    on:input={() => (error = "")}
                  />
                </div>
              </div>
            </div>

            <div class="header-block">
              <label class="check-line">
                <input type="checkbox" bind:checked={sendReferer} />
                <span>Send the source page as Referer</span>
              </label>
              <input
                class="input compact"
                type="text"
                bind:value={referer}
                placeholder="https://example.com/page-with-the-link"
                spellcheck="false"
                disabled={!sendReferer}
              />
            </div>

            <div class="header-block">
              <label class="check-line">
                <input type="checkbox" bind:checked={sendUserAgent} />
                <span>Send the browser User-Agent</span>
              </label>
              <input
                class="input compact"
                type="text"
                bind:value={userAgent}
                placeholder="Mozilla/5.0 …"
                spellcheck="false"
                disabled={!sendUserAgent}
              />
            </div>

            <p class="hint">Headers and credentials stay in memory for this session only.</p>
          </div>
        </div>
      </div>

      {#if error}
        <div class="error" role="alert">
          <Icon name="alert" size={15} />
          <span>{error}</span>
        </div>
      {/if}

      <footer class="foot">
        <button class="btn btn-ghost btn-sm" type="button" disabled={busy || $captureQueue.length <= 1} on:click={skipAll}>
          Skip all
        </button>
        <span class="foot-hint"><kbd>⌘</kbd><kbd>↵</kbd> add</span>
        <div class="spacer"></div>
        <button class="btn btn-ghost" type="button" disabled={busy} on:click={skip}>Skip</button>
        <button class="btn btn-primary" type="submit" disabled={busy}>
          {busy ? "Adding…" : "Download"}
        </button>
      </footer>
    </form>
  </section>
{/if}

<style>
  .capture {
    position: fixed;
    top: 50%;
    left: 50%;
    translate: -50% -50%;
    z-index: calc(var(--z-modal) + 1);
    display: flex;
    flex-direction: column;
    width: min(620px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    border-radius: 26px;
    overflow: hidden;
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 20px 22px 16px;
    border-bottom: 1px solid var(--divider);
  }

  .source-icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: 13px;
    background: var(--accent-soft);
    color: var(--accent);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.25);
  }

  .head-copy {
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 0;
  }

  .title-row h2 {
    font-size: var(--text-xl);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .source-url {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pair-note {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin-top: 4px;
    padding: 7px 9px;
    border-radius: 10px;
    background: var(--accent-soft);
    color: var(--text-secondary);
    font-size: var(--text-xs);
    line-height: 1.4;
  }

  .pair-note :global(.icon) {
    margin-top: 1px;
    color: var(--accent);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 0;
    padding: 18px 22px 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-width: 0;
  }

  .filename-input {
    height: 48px;
    font-size: var(--text-lg);
    font-weight: 600;
  }

  .grid-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    align-items: start;
  }

  .path-chip {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    height: 44px;
    padding: 0 12px;
    border: 1px solid var(--divider);
    border-radius: var(--radius-control);
    background: var(--control-bg);
    color: var(--text-secondary);
  }

  .path-chip :global(.icon) {
    color: var(--text-tertiary);
  }

  .path-chip span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-xs);
  }

  .advanced-toggle {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    width: 100%;
    height: 38px;
    padding: 0 12px;
    border: 1px solid var(--divider);
    border-radius: 13px;
    background: var(--control-bg);
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: 600;
    transition:
      background var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out);
  }

  .advanced-toggle:hover {
    border-color: var(--control-border-hover);
    background: var(--control-bg-hover);
  }

  .advanced-toggle > span:first-child {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }

  .chevron {
    display: grid;
    place-items: center;
    transition: transform var(--duration-base) var(--ease-spring);
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .advanced-wrap {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows var(--duration-slow) var(--ease-spring),
      opacity var(--duration-base) var(--ease-out);
  }

  .advanced-wrap.open {
    grid-template-rows: 1fr;
    opacity: 1;
  }

  .advanced-clip {
    overflow: hidden;
  }

  .advanced {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 2px 0 4px;
  }

  .unit-input {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .unit-input .input {
    flex: 1;
    min-width: 0;
  }

  .unit-input span {
    flex: none;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
  }

  .checksum-row {
    display: grid;
    grid-template-columns: 108px minmax(0, 1fr);
    gap: 6px;
  }

  .header-block {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .check-line {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: 500;
    cursor: pointer;
  }

  .check-line input {
    margin: 0;
    accent-color: var(--accent);
  }

  .error {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    padding: 9px 11px;
    border-radius: 13px;
    background: var(--danger-soft);
    color: var(--danger);
    font-size: var(--text-sm);
    line-height: 1.45;
  }

  .error :global(.icon) {
    margin-top: 1px;
  }

  .foot {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
    margin: 0 -22px;
    padding: 14px 22px 16px;
    border-top: 1px solid var(--divider);
    background: var(--control-bg);
  }

  .foot-hint {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
  }

  .foot-hint kbd {
    padding: 2px 5px;
    border: 1px solid var(--control-border);
    border-radius: 5px;
    background: var(--control-bg);
    font-size: var(--text-2xs);
  }

  .spacer {
    flex: 1;
  }

  @media (max-width: 620px) {
    .grid-2 {
      grid-template-columns: 1fr;
    }

    .capture {
      max-height: calc(100vh - 24px);
    }

    .head,
    .body {
      padding-left: 18px;
      padding-right: 18px;
    }

    .foot {
      margin: 0 -18px;
      padding-left: 18px;
      padding-right: 18px;
    }

    .foot-hint {
      display: none;
    }
  }
</style>
