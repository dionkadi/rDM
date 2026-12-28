<script lang="ts">
  import { tick } from "svelte";
  import { fade } from "svelte/transition";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import type { BrowserKind, CookieImportResult, Download } from "../types";
  import * as api from "../api";
  import { showToast } from "../stores/ui";
  import { focusTrap } from "../utils/focusTrap";
  import { materialize } from "../utils/transitions";
  import { authTarget } from "./authTarget";
  import Icon from "./Icon.svelte";
  import SelectMenu from "./SelectMenu.svelte";

  const BROWSERS = [
    { value: "firefox", label: "Firefox" },
    { value: "chromium", label: "Chromium (Linux only)" },
  ];

  type AuthKind = "none" | "basic" | "bearer" | "digest";
  const AUTH_KINDS: Array<{ key: AuthKind; label: string }> = [
    { key: "none", label: "None" },
    { key: "basic", label: "Basic" },
    { key: "bearer", label: "Bearer" },
    { key: "digest", label: "Digest" },
  ];

  let targetId: string | null = null;
  let authKind: AuthKind = "none";
  let basicUser = "";
  let basicPass = "";
  let bearerToken = "";
  let digestUser = "";
  let digestPass = "";
  const SECTIONS = ["auth", "headers", "cookies"] as const;
  type Section = (typeof SECTIONS)[number];
  let section: Section = "auth";
  let error = "";

  type HeaderRow = { key: string; value: string };
  let headers: HeaderRow[] = [];
  let cookieImport: CookieImportResult | null = null;
  let cookieImporting = false;
  let cookieBrowser: BrowserKind = "firefox";
  let cookieHost = "";
  let cookiePathOverride = "";
  let selectedCookieKeys: Set<string> = new Set();
  let busy = false;

  $: visible = $authTarget;

  $: if (visible && visible.id !== targetId) {
    targetId = visible.id;
    resetFromDownload(visible.download);
  } else if (!visible && targetId !== null) {
    targetId = null;
  }

  function resetFromDownload(d: Download) {
    authKind = "none";
    basicUser = "";
    basicPass = "";
    bearerToken = "";
    digestUser = "";
    digestPass = "";
    headers = [
      { key: "Referer", value: "" },
      { key: "User-Agent", value: "" },
      { key: "Cookie", value: "" },
    ];
    cookieImport = null;
    cookieImporting = false;
    selectedCookieKeys = new Set();
    cookiePathOverride = "";
    section = "auth";
    error = "";
    busy = false;
    try {
      cookieHost = new URL(d.url).host;
    } catch {
      cookieHost = "";
    }
  }

  function cookieKey(c: { name: string; host: string }): string {
    return `${c.name}@${c.host}`;
  }

  function addHeaderRow() {
    headers = [...headers, { key: "", value: "" }];
  }

  function removeHeaderRow(i: number) {
    headers = headers.filter((_, idx) => idx !== i);
  }

  function authPayload(): api.HeadersAuth {
    if (authKind === "none") return { kind: "none" };
    if (authKind === "basic") return { kind: "basic", username: basicUser, password: basicPass };
    if (authKind === "bearer") return { kind: "bearer", token: bearerToken };
    return { kind: "digest", username: digestUser, password: digestPass };
  }

  async function importCookies() {
    if (cookieImporting) return;
    cookieImporting = true;
    error = "";
    try {
      const result = await api.importBrowserCookies(
        cookieBrowser,
        cookieHost,
        cookiePathOverride || undefined,
      );
      cookieImport = result;
      selectedCookieKeys = new Set(result.cookies.map((c) => cookieKey(c)));
      if (result.count === 0) {
        showToast({
          kind: "info",
          title: "No cookies found",
          message: cookieHost ? `No cookies for "${cookieHost}" in ${cookieBrowser}.` : `No cookies in ${cookieBrowser}.`,
        });
      } else {
        showToast({
          kind: "success",
          title: `Found ${result.count} cookie${result.count === 1 ? "" : "s"}`,
          message: cookieHost ? `For "${cookieHost}" in ${cookieBrowser}.` : `In ${cookieBrowser}.`,
        });
      }
    } catch (e) {
      error = String(e);
      showToast({ kind: "error", title: "Cookie import failed", message: String(e) });
      cookieImport = null;
    } finally {
      cookieImporting = false;
    }
  }

  async function pickCookieFile() {
    try {
      const picked = await openDialog({
        multiple: false,
        directory: false,
        title: "Choose the browser cookie database",
        filters: [
          { name: "SQLite databases", extensions: ["sqlite", "db"] },
          { name: "All files", extensions: ["*"] },
        ],
      });
      if (typeof picked === "string") cookiePathOverride = picked;
    } catch (e) {
      if (!String(e).toLowerCase().includes("cancel")) {
        showToast({ kind: "error", title: "File picker failed", message: String(e) });
      }
    }
  }

  function toggleCookie(key: string, checked: boolean) {
    const next = new Set(selectedCookieKeys);
    if (checked) next.add(key);
    else next.delete(key);
    selectedCookieKeys = next;
  }

  function chooseBrowser(value: string) {
    cookieBrowser = value as BrowserKind;
    cookieImport = null;
  }

  function selectAllCookies() {
    if (!cookieImport) return;
    selectedCookieKeys = new Set(cookieImport.cookies.map((c) => cookieKey(c)));
  }

  function deselectAllCookies() {
    selectedCookieKeys = new Set();
  }

  function applyCookieImportToHeader() {
    if (!cookieImport) return;
    const picked = cookieImport.cookies.filter((c) => selectedCookieKeys.has(cookieKey(c)));
    if (picked.length === 0) {
      showToast({ kind: "info", title: "No cookies selected", message: "Pick at least one cookie to apply." });
      return;
    }
    const headerValue = picked.map((c) => `${c.name}=${c.value}`).join("; ");
    headers = headers.map((h) =>
      h.key.trim().toLowerCase() === "cookie" ? { key: "Cookie", value: headerValue } : h,
    );
    if (!headers.some((h) => h.key.trim().toLowerCase() === "cookie")) {
      headers = [...headers, { key: "Cookie", value: headerValue }];
    }
    showToast({ kind: "success", title: "Cookie header updated", duration: 1800 });
  }

  async function apply() {
    if (!visible || busy) return;
    busy = true;
    error = "";
    try {
      const headerMap: Record<string, string> = {};
      for (const h of headers) {
        const key = h.key.trim();
        if (key !== "" && h.value !== "") headerMap[key] = h.value;
      }
      await api.setDownloadAuth(visible.id, headerMap, authPayload());
      showToast({ kind: "success", title: "Auth applied" });
      close();
    } catch (e) {
      error = String(e);
      showToast({ kind: "error", title: "Couldn't apply auth", message: String(e) });
    } finally {
      busy = false;
    }
  }

  function close() {
    if (busy) return;
    authTarget.set(null);
  }

  /** Arrow keys move between the tabs (the tablist pattern) and keep
   *  focus on the newly selected tab. */
  function onTabKeydown(e: KeyboardEvent) {
    const order: readonly string[] = SECTIONS;
    const current = order.indexOf(section);
    let next = current < 0 ? 0 : current;
    if (e.key === "ArrowLeft") next = (current - 1 + order.length) % order.length;
    else if (e.key === "ArrowRight") next = (current + 1) % order.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = order.length - 1;
    else return;
    e.preventDefault();
    section = SECTIONS[next];
    void tick().then(() => document.getElementById(`auth-tab-${section}`)?.focus());
  }

  function onKeydown(e: KeyboardEvent) {
    if (!visible) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      e.stopPropagation();
      void apply();
    }
  }
</script>

<svelte:window on:keydown={onKeydown} />

{#if visible}
  <div class="scrim" transition:fade={{ duration: 160 }} aria-hidden="true"></div>
  <section
    class="auth glass-strong"
    role="dialog"
    aria-modal="true"
    aria-labelledby="auth-title"
    use:focusTrap
    transition:materialize={{ y: 18, duration: 320 }}
  >
    <header class="head">
      <span class="head-icon"><Icon name="lock" size={20} /></span>
      <div class="head-copy">
        <h2 id="auth-title">Auth &amp; headers</h2>
        <span class="filename">{visible.download.filename || visible.download.url}</span>
      </div>
      <button class="icon-btn sm" type="button" aria-label="Close auth dialog" on:click={close}>
        <Icon name="x" size={16} stroke={2.1} />
      </button>
    </header>

    <div
      class="tabs"
      role="tablist"
      aria-label="Auth sections"
      tabindex="-1"
      on:keydown={onTabKeydown}
    >
      <button
        id="auth-tab-auth"
        class="tab"
        class:active={section === "auth"}
        type="button"
        role="tab"
        aria-selected={section === "auth"}
        aria-controls="auth-panel"
        tabindex={section === "auth" ? 0 : -1}
        data-autofocus
        on:click={() => (section = "auth")}
      >
        <Icon name="key" size={15} /> Authorization
      </button>
      <button
        id="auth-tab-headers"
        class="tab"
        class:active={section === "headers"}
        type="button"
        role="tab"
        aria-selected={section === "headers"}
        aria-controls="auth-panel"
        tabindex={section === "headers" ? 0 : -1}
        on:click={() => (section = "headers")}
      >
        <Icon name="sliders" size={15} /> Headers
      </button>
      <button
        id="auth-tab-cookies"
        class="tab"
        class:active={section === "cookies"}
        type="button"
        role="tab"
        aria-selected={section === "cookies"}
        aria-controls="auth-panel"
        tabindex={section === "cookies" ? 0 : -1}
        on:click={() => (section = "cookies")}
      >
        <Icon name="globe" size={15} /> Cookies
      </button>
    </div>

    <div class="body" id="auth-panel" role="tabpanel" aria-labelledby={`auth-tab-${section}`}>
      {#if section === "auth"}
        <div class="field">
          <span class="field-label">Authorization</span>
          <div class="segmented" role="group" aria-label="Authorization type">
            {#each AUTH_KINDS as option}
              <button
                class="seg-btn"
                class:active={authKind === option.key}
                type="button"
                aria-pressed={authKind === option.key}
                title={option.key === "digest" ? "Digest is downgraded to Basic by the engine" : undefined}
                on:click={() => {
                  authKind = option.key;
                  error = "";
                }}
              >
                {option.label}
              </button>
            {/each}
          </div>
        </div>

        {#if authKind === "basic"}
          <div class="grid-2">
            <label class="field">
              <span class="field-label">Username</span>
              <input class="input" type="text" bind:value={basicUser} autocomplete="off" />
            </label>
            <label class="field">
              <span class="field-label">Password</span>
              <input class="input" type="password" bind:value={basicPass} autocomplete="off" />
            </label>
          </div>
        {:else if authKind === "bearer"}
          <label class="field">
            <span class="field-label">Token</span>
            <input class="input" type="password" bind:value={bearerToken} placeholder="eyJhbGciOi…" autocomplete="off" />
          </label>
        {:else if authKind === "digest"}
          <div class="grid-2">
            <label class="field">
              <span class="field-label">Username</span>
              <input class="input" type="text" bind:value={digestUser} autocomplete="off" />
            </label>
            <label class="field">
              <span class="field-label">Password</span>
              <input class="input" type="password" bind:value={digestPass} autocomplete="off" />
            </label>
          </div>
          <div class="warning">
            <Icon name="alert" size={15} />
            <span>Digest auth is downgraded to Basic by the engine in this version.</span>
          </div>
        {:else}
          <div class="info-card">
            <span class="info-icon"><Icon name="shield" size={19} /></span>
            <div>
              <span class="label">No authorization header</span>
              <p class="hint">Add credentials here, or switch to Headers to attach a Referer, User-Agent or Cookie.</p>
            </div>
          </div>
        {/if}
        <p class="hint">Credentials are held in memory for this session only. Restarting DM clears them.</p>

      {:else if section === "headers"}
        <div class="section-head">
          <div>
            <span class="label">Extra headers</span>
            <p class="hint">Sent with every request for this download.</p>
          </div>
          <button class="btn btn-sm" type="button" on:click={addHeaderRow}>
            <Icon name="plus" size={14} stroke={2.2} /> Add row
          </button>
        </div>
        <div class="header-table">
          {#each headers as row, i (i)}
            <div class="header-row">
              <input
                class="input compact"
                type="text"
                bind:value={row.key}
                placeholder="Header-Name"
                aria-label="Header name"
                spellcheck="false"
              />
              <input
                class="input compact"
                type="text"
                bind:value={row.value}
                placeholder="value"
                aria-label="Header value"
                spellcheck="false"
              />
              <button
                class="icon-btn sm plain danger"
                type="button"
                aria-label="Remove header row"
                title="Remove row"
                on:click={() => removeHeaderRow(i)}
              >
                <Icon name="x" size={14} stroke={2.2} />
              </button>
            </div>
          {/each}
        </div>
        <p class="hint">
          The engine filters <code>Host</code>, <code>Content-Length</code> and <code>Accept-Encoding</code>.
        </p>

      {:else}
        <div class="section-head">
          <div>
            <span class="label">Import cookies from a browser</span>
            <p class="hint">Useful for login-gated downloads on a site you're already signed in to.</p>
          </div>
        </div>
        <div class="cookie-controls">
          <div class="browser-select">
            <SelectMenu
              value={cookieBrowser}
              options={BROWSERS}
              ariaLabel="Browser"
              size="sm"
              on:change={(e) => chooseBrowser(e.detail)}
            />
          </div>
          <input
            class="input compact"
            type="text"
            bind:value={cookieHost}
            placeholder="Host filter, e.g. example.com"
            aria-label="Cookie host filter"
            spellcheck="false"
            on:input={() => (cookieImport = null)}
          />
          <button class="btn btn-sm" type="button" title="Pick a non-default cookie database" on:click={pickCookieFile}>
            File…
          </button>
          <button class="btn btn-sm btn-primary" type="button" disabled={cookieImporting} on:click={importCookies}>
            {cookieImporting ? "Reading…" : "Import"}
          </button>
        </div>
        {#if cookiePathOverride}
          <p class="hint mono path-override">{cookiePathOverride}</p>
        {/if}

        {#if cookieImport}
          {#if cookieImport.cookies.length > 0}
            <div class="cookie-list">
              {#each cookieImport.cookies as c (cookieKey(c))}
                <label class="cookie-row" class:checked={selectedCookieKeys.has(cookieKey(c))}>
                  <input
                    type="checkbox"
                    checked={selectedCookieKeys.has(cookieKey(c))}
                    on:change={(e) => toggleCookie(cookieKey(c), e.currentTarget.checked)}
                  />
                  <span class="cookie-name">{c.name}</span>
                  <span class="cookie-value mono" title={c.value}>{c.value}</span>
                  <span class="cookie-host mono">{c.host}</span>
                  {#if c.secure}<span class="secure" title="Secure-only cookie"><Icon name="lock" size={12} /></span>{/if}
                </label>
              {/each}
            </div>
            <div class="cookie-actions">
              <button class="btn btn-ghost btn-sm" type="button" on:click={selectAllCookies}>Select all</button>
              <button class="btn btn-ghost btn-sm" type="button" on:click={deselectAllCookies}>Select none</button>
              <div class="spacer"></div>
              <button class="btn btn-sm" type="button" on:click={applyCookieImportToHeader}>
                Apply as Cookie header
              </button>
            </div>
          {:else}
            <div class="info-card">
              <span class="info-icon"><Icon name="info" size={19} /></span>
              <div>
                <span class="label">No cookies matched</span>
                <p class="hint">Try clearing the host filter or choosing another browser profile database.</p>
              </div>
            </div>
          {/if}
        {:else}
          <div class="info-card">
            <span class="info-icon"><Icon name="clipboard" size={19} /></span>
            <div>
              <span class="label">Nothing imported yet</span>
              <p class="hint">Pick a browser and import to see matching cookies. Selected cookies become a Cookie header.</p>
            </div>
          </div>
        {/if}
      {/if}

      {#if error}
        <div class="error" role="alert">
          <Icon name="alert" size={15} />
          <span>{error}</span>
        </div>
      {/if}
    </div>

    <footer class="foot">
      <span class="foot-hint"><kbd>⌘</kbd><kbd>↵</kbd> apply</span>
      <div class="spacer"></div>
      <button class="btn btn-ghost" type="button" disabled={busy} on:click={close}>Cancel</button>
      <button class="btn btn-primary" type="button" disabled={busy} on:click={apply}>
        {busy ? "Applying…" : "Apply"}
      </button>
    </footer>
  </section>
{/if}

<style>
  .auth {
    position: fixed;
    top: 50%;
    left: 50%;
    translate: -50% -50%;
    z-index: calc(var(--z-modal) + 1);
    display: flex;
    flex-direction: column;
    width: min(740px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    border-radius: 26px;
    overflow: hidden;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 11px;
    flex: none;
    padding: 18px 20px 14px;
    border-bottom: 1px solid var(--divider);
  }

  .head-icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 38px;
    height: 38px;
    border-radius: 13px;
    background: var(--accent-soft);
    color: var(--accent);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.25);
  }

  .head-copy {
    flex: 1;
    min-width: 0;
  }

  .head-copy h2 {
    font-size: var(--text-xl);
  }

  .filename {
    display: block;
    margin-top: 2px;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tabs {
    display: flex;
    align-items: center;
    gap: 3px;
    flex: none;
    padding: 10px 20px;
    border-bottom: 1px solid var(--divider);
    background: var(--control-bg);
  }

  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border: 1px solid transparent;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: 600;
    transition:
      background var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out);
  }

  .tab:hover {
    color: var(--text-primary);
  }

  .tab.active {
    border-color: var(--glass-border);
    background: var(--control-bg-hover);
    color: var(--accent);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: 14px;
    flex: 1;
    min-height: 0;
    padding: 18px 20px 20px;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-width: 0;
  }

  .grid-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }

  .segmented {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--control-border);
    border-radius: var(--radius-pill);
    background: var(--control-bg);
    width: fit-content;
  }

  .seg-btn {
    height: 28px;
    padding: 0 13px;
    border: 0;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: 600;
    transition:
      background var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out);
  }

  .seg-btn:hover {
    color: var(--text-primary);
  }

  .seg-btn.active {
    background: var(--accent-soft-strong);
    color: var(--accent);
  }

  .warning {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    padding: 9px 11px;
    border-radius: 13px;
    background: var(--warning-soft);
    color: var(--warning);
    font-size: var(--text-sm);
    line-height: 1.45;
  }

  .info-card {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 13px 14px;
    border: 1px solid var(--divider);
    border-radius: 16px;
    background: var(--control-bg);
  }

  .info-icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 10px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .info-card .label {
    display: block;
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .info-card .hint {
    margin-top: 3px;
  }

  .section-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
  }

  .section-head .label {
    display: block;
    color: var(--text-primary);
    font-size: var(--text-md);
    font-weight: 600;
  }

  .section-head .hint {
    margin-top: 3px;
  }

  .header-table {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .header-row {
    display: grid;
    grid-template-columns: 170px minmax(0, 1fr) 32px;
    gap: 6px;
    align-items: center;
  }

  .cookie-controls {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .browser-select {
    flex: 0 1 180px;
    min-width: 150px;
  }

  .cookie-controls > .input {
    flex: 1 1 180px;
    min-width: 0;
  }

  .path-override {
    overflow-wrap: anywhere;
    font-size: var(--text-2xs);
  }

  .cookie-list {
    display: flex;
    flex-direction: column;
    max-height: 210px;
    overflow-y: auto;
    overscroll-behavior: contain;
    border: 1px solid var(--divider);
    border-radius: 16px;
    background: var(--control-bg);
  }

  .cookie-row {
    display: grid;
    grid-template-columns: 18px 120px minmax(0, 1fr) 130px 18px;
    gap: 7px;
    align-items: center;
    padding: 8px 10px;
    border-bottom: 1px solid var(--divider);
    color: var(--text-secondary);
    font-size: var(--text-xs);
    cursor: pointer;
  }

  .cookie-row:last-child {
    border-bottom: 0;
  }

  .cookie-row:hover,
  .cookie-row.checked {
    background: var(--control-bg-hover);
  }

  .cookie-row input {
    margin: 0;
    accent-color: var(--accent);
  }

  .cookie-name {
    color: var(--text-primary);
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cookie-value,
  .cookie-host {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cookie-host {
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
  }

  .secure {
    color: var(--success);
  }

  .cookie-actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .spacer {
    flex: 1;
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
    padding: 13px 20px 15px;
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

  code {
    padding: 1px 4px;
    border-radius: 4px;
    background: var(--control-bg);
    font-size: var(--text-2xs);
  }

  @media (max-width: 680px) {
    .grid-2 {
      grid-template-columns: 1fr;
    }

    .header-row {
      grid-template-columns: 1fr 1fr 32px;
    }

    .cookie-row {
      grid-template-columns: 18px 90px minmax(0, 1fr) 18px;
    }

    .cookie-host {
      display: none;
    }

    .foot-hint {
      display: none;
    }
  }
</style>
