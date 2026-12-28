<script lang="ts">
  import { createEventDispatcher, tick } from "svelte";
  import type { Settings } from "../types";
  import Icon from "./Icon.svelte";
  import SelectMenu from "./SelectMenu.svelte";
  import { settings } from "../stores/settings";
  import { clipboardUrl, showToast } from "../stores/ui";
  import { addDownloadFromUrl } from "../actions/addDownload";
  import { filenameFromUrl, splitUrls } from "../utils/formatters";
  import { inert } from "../utils/inert";

  const CHECKSUM_ALGOS = [
    { value: "md5", label: "MD5" },
    { value: "sha1", label: "SHA-1" },
    { value: "sha256", label: "SHA-256" },
    { value: "sha512", label: "SHA-512" },
  ];

  const dispatch = createEventDispatcher<{ added: void }>();

  let url = "";
  let category = "";
  let checksumAlgo = "sha256";
  let checksumExpected = "";
  let limitMB = "";
  let showAdvanced = false;
  let error = "";
  let busy = false;
  let inputEl: HTMLInputElement | null = null;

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

  $: targets = splitUrls(url);
  $: clipboardTargets = splitUrls($clipboardUrl);
  $: canAdd = targets.length > 0 && !busy;
  $: resolvedDir = resolveDirFor(category, $settings);

  function resolveDirFor(catId: string, s: Settings | null): string {
    if (!s) return "";
    const fallback = typeof s.defaultDirectory === "string" ? s.defaultDirectory : String(s.defaultDirectory ?? "");
    if (!catId) return fallback;
    const cat = s.categories.find((c) => c.id === catId);
    return cat?.directory || fallback;
  }

  function currentChecksum(): { algorithm: string; expected: string } | null {
    const expected = checksumExpected.trim();
    return expected ? { algorithm: checksumAlgo, expected } : null;
  }

  function limitForNew(): number | null {
    const raw = limitMB.trim();
    if (raw === "") return null;
    const mb = Number(raw);
    if (!Number.isFinite(mb) || mb < 0) return null;
    if (mb === 0) return null;
    return Math.round(mb * 1024 * 1024);
  }

  function resetAfterAdd() {
    url = "";
    checksumExpected = "";
    limitMB = "";
    showAdvanced = false;
    error = "";
  }

  interface QueueResult {
    added: number;
    failed: string[];
    firstError: string;
  }

  /** Queue every URL, continuing past a rejection so one bad link does
   *  not sink the whole paste. */
  async function queueUrls(list: string[]): Promise<QueueResult> {
    let added = 0;
    const failed: string[] = [];
    let firstError = "";
    for (const target of list) {
      try {
        await addDownloadFromUrl({
          url: target,
          category: category || null,
          checksum: currentChecksum(),
          speedLimit: limitForNew(),
        });
        added++;
      } catch (e) {
        failed.push(target);
        if (!firstError) firstError = String(e);
      }
    }
    return { added, failed, firstError };
  }

  function validateCommon(): string | null {
    const rawLimit = limitMB.trim();
    if (rawLimit !== "" && (!Number.isFinite(Number(rawLimit)) || Number(rawLimit) < 0)) {
      return "Speed limit must be zero or a positive number of MB/s.";
    }
    if (targets.length > 1 && currentChecksum()) {
      return "A checksum can only be applied to one URL at a time.";
    }
    return null;
  }

  function announce(result: QueueResult, list: string[]) {
    if (result.added > 0) {
      dispatch("added");
      showToast({
        kind: "success",
        title: result.added === 1 ? "Download added" : `${result.added} downloads added`,
        message: list[0] ? filenameFromUrl(list[0]) : "",
      });
    }
    if (result.failed.length > 0) {
      showToast({
        kind: "error",
        title:
          result.added > 0
            ? `${result.failed.length} couldn't be added`
            : "Couldn't add download",
        message: result.firstError,
      });
    }
  }

  /**
   * A single-line `<input>` strips newlines from a multi-line paste,
   * which would glue `a\nb` into one invalid token. Normalise any paste
   * that is not a plain single URL to a space-separated list first.
   */
  function onUrlPaste(e: ClipboardEvent) {
    const text = e.clipboardData?.getData("text/plain") ?? "";
    const pasted = splitUrls(text);
    if (pasted.length === 0) return;
    if (pasted.length === 1 && text.trim() === pasted[0]) return;
    e.preventDefault();
    url = pasted.join(" ");
    error = "";
  }

  async function submit() {
    if (!url.trim()) {
      error = "Paste a link to download.";
      inputEl?.focus();
      return;
    }
    if (targets.length === 0) {
      error = "Enter a complete http(s) URL.";
      inputEl?.focus();
      return;
    }
    const validation = validateCommon();
    if (validation) {
      error = validation;
      return;
    }

    busy = true;
    error = "";
    try {
      const result = await queueUrls(targets);
      announce(result, targets);
      if (result.failed.length === 0) {
        resetAfterAdd();
      } else {
        // Keep only the rejected URLs so a partial paste is easy to retry.
        url = result.failed.join(" ");
        error =
          result.added > 0
            ? `${result.added} added, ${result.failed.length} failed: ${result.firstError}`
            : result.firstError;
      }
      await tick();
      inputEl?.focus();
      inputEl?.select();
    } finally {
      busy = false;
    }
  }

  async function addFromClipboard() {
    if (clipboardTargets.length === 0) return;
    if (clipboardTargets.length > 1 && currentChecksum()) {
      error = "A checksum can only be applied to one URL at a time.";
      return;
    }
    busy = true;
    error = "";
    try {
      const result = await queueUrls(clipboardTargets);
      announce(result, clipboardTargets);
      if (result.failed.length === 0) {
        clipboardUrl.set("");
        resetAfterAdd();
      } else {
        clipboardUrl.set(result.failed.join(" "));
        error =
          result.added > 0
            ? `${result.added} added, ${result.failed.length} failed: ${result.firstError}`
            : result.firstError;
      }
      await tick();
      inputEl?.focus();
    } finally {
      busy = false;
    }
  }

  export async function focusInput() {
    await tick();
    inputEl?.focus();
    inputEl?.select();
  }
</script>

<section class="composer glass-card" aria-labelledby="composer-title">
  <form on:submit|preventDefault={submit} novalidate>
    <div class="intro">
      <div>
        <h2 id="composer-title">Add a download</h2>
        <p class="hint">Paste one or more links, or drop them anywhere in the window.</p>
      </div>
    </div>

    <div class="row">
      <label class="url-field">
        <span class="url-icon"><Icon name="link" size={18} /></span>
        <span class="sr-only">Download URL</span>
        <input
          bind:this={inputEl}
          type="text"
          inputmode="url"
          bind:value={url}
          on:input={() => (error = "")}
          on:paste={onUrlPaste}
          placeholder="https://example.com/file.zip — paste several, space or newline separated"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          disabled={busy}
        />
      </label>

      <div class="category">
        <SelectMenu
          value={category}
          options={categoryOptions}
          ariaLabel="Save category"
          placeholder="Default location"
          size="sm"
          on:change={(e) => (category = e.detail)}
        />
      </div>

      <button
        class="btn btn-ghost options-btn"
        type="button"
        aria-expanded={showAdvanced}
        aria-controls="add-options"
        on:click={() => (showAdvanced = !showAdvanced)}
      >
        <span>Options</span>
        <span class="chevron" class:open={showAdvanced}><Icon name="chevron-down" size={14} /></span>
      </button>

      <button class="btn btn-primary submit-btn" type="submit" disabled={!canAdd}>
        {#if busy}
          <span class="spinner" aria-hidden="true"></span>
          Adding…
        {:else}
          <Icon name="plus" size={15} stroke={2.2} />
          Add
        {/if}
      </button>
    </div>

    <div class="advanced-wrap" class:open={showAdvanced} id="add-options">
      <div class="advanced-clip">
        <div class="advanced" use:inert={!showAdvanced} aria-hidden={!showAdvanced}>
          <div class="field">
            <span class="field-label">Checksum</span>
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
                on:input={() => (error = "")}
                placeholder="Expected hash (optional)"
                autocomplete="off"
                spellcheck="false"
              />
            </div>
            <span class="hint">Verified after the transfer finishes.</span>
          </div>

          <div class="field">
            <label class="field-label" for="new-limit">Speed limit for this file</label>
            <div class="limit-field">
              <input
                id="new-limit"
                class="input compact numeric"
                type="text"
                inputmode="decimal"
                bind:value={limitMB}
                on:input={() => (error = "")}
                placeholder="No limit"
                autocomplete="off"
              />
              <span class="limit-unit">MB/s</span>
            </div>
            <span class="hint">Leave empty for the global limit.</span>
          </div>

          <div class="field">
            <span class="field-label">Save location</span>
            <div class="path-chip" title={resolvedDir || "—"}>
              <Icon name="folder" size={15} />
              <span class="mono">{resolvedDir || "—"}</span>
            </div>
            <span class="hint">Resolved from the selected category.</span>
          </div>
        </div>
      </div>
    </div>

    {#if clipboardTargets.length > 0}
      <div class="clipboard-row">
        <span class="clipboard-url">
          <Icon name="clipboard" size={14} />
          <span class="truncate">
            {clipboardTargets.length === 1
              ? clipboardTargets[0]
              : `${clipboardTargets.length} links on the clipboard`}
          </span>
        </span>
        <button class="btn btn-ghost btn-sm" type="button" disabled={busy} on:click={addFromClipboard}>
          {clipboardTargets.length === 1 ? "Add from clipboard" : `Add ${clipboardTargets.length} links`}
        </button>
      </div>
    {/if}

    {#if error}
      <div class="error" role="alert">
        <Icon name="alert" size={15} />
        <span>{error}</span>
      </div>
    {/if}
  </form>

  <div class="composer-foot">
    <span class="save-to" title={resolvedDir || "Default Downloads folder"}>
      <Icon name="folder" size={14} />
      <span>Saving to</span>
      <span class="mono foot-path">{resolvedDir || "Default Downloads folder"}</span>
    </span>
    <span class="drop-hint"><Icon name="upload" size={13} /> Drop links anywhere</span>
  </div>
</section>

<style>
  .composer {
    display: flex;
    flex-direction: column;
    padding: 20px 22px 18px;
    border-radius: var(--radius-card);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 14px;
    flex: 1;
  }

  .intro {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .intro h2 {
    font-size: var(--text-2xl);
  }

  .intro .hint {
    margin-top: 3px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .url-field {
    display: flex;
    align-items: center;
    gap: 9px;
    flex: 1 1 230px;
    min-width: 0;
    height: 44px;
    padding: 0 12px;
    border: 1px solid var(--field-border);
    border-radius: var(--radius-control);
    background: var(--field-bg);
    box-shadow: var(--field-inset);
    transition:
      background var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out);
  }

  .url-field:hover {
    border-color: var(--control-border-hover);
    box-shadow: var(--field-inset);
  }

  .url-field:focus-within {
    border-color: var(--focus-ring);
    background: var(--field-bg-focus);
    box-shadow: var(--field-inset), 0 0 0 4px var(--focus-soft),
      0 0 24px -10px var(--accent-glow);
  }

  .url-field:focus-within .url-icon {
    color: var(--accent);
  }

  .url-icon {
    display: grid;
    place-items: center;
    color: var(--text-tertiary);
    transition: color var(--duration-fast) var(--ease-out);
  }

  .url-field input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-primary);
    font-size: var(--text-md);
    outline: none;
  }

  .url-field input::placeholder {
    color: var(--text-tertiary);
  }

  .category {
    flex: 0 1 148px;
    min-width: 128px;
  }

  .options-btn {
    height: 36px;
    min-height: 36px;
    padding: 0 10px;
    font-size: var(--text-sm);
  }

  .chevron {
    display: grid;
    place-items: center;
    transition: transform var(--duration-base) var(--ease-spring);
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .submit-btn {
    height: 44px;
    min-height: 44px;
    padding: 0 17px;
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
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 14px 16px;
    padding-top: 2px;
  }

  .checksum-row {
    display: grid;
    grid-template-columns: 108px minmax(0, 1fr);
    gap: 6px;
  }

  .limit-field {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .limit-field .input {
    flex: 1;
    min-width: 0;
  }

  .limit-unit {
    flex: none;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
  }

  .path-chip {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--divider);
    border-radius: 10px;
    background: var(--control-sheen), var(--control-bg);
    color: var(--text-secondary);
    box-shadow: inset 0 1px 0 var(--control-highlight);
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

  .clipboard-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 7px 8px 7px 11px;
    border: 1px solid var(--divider);
    border-radius: 14px;
    background: var(--glass-sheen), var(--control-bg);
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .clipboard-url {
    display: flex;
    align-items: center;
    gap: 7px;
    flex: 1;
    min-width: 0;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .clipboard-url :global(.icon) {
    color: var(--text-tertiary);
  }

  .clipboard-row .btn {
    flex: none;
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

  .composer-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--divider);
    color: var(--text-tertiary);
    font-size: var(--text-xs);
  }

  .save-to {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .foot-path {
    color: var(--text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .drop-hint {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex: none;
    color: var(--text-tertiary);
    white-space: nowrap;
  }

  .spinner {
    width: 13px;
    height: 13px;
    border: 2px solid currentColor;
    border-right-color: transparent;
    border-radius: 50%;
    animation: spin 0.7s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  /* Desktop/tablet: keep the composer on one line and let the URL
     field absorb the extra width instead of orphaning the Add button
     on its own row when the sidebar collapses. */
  @media (min-width: 700px) {
    .row {
      flex-wrap: nowrap;
    }
  }

  @media (max-width: 700px) {
    .composer {
      padding: 18px;
    }

    .category {
      flex: 1 1 150px;
    }

    .drop-hint {
      display: none;
    }
  }
</style>
