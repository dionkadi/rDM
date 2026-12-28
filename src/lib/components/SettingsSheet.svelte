<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { fade } from "svelte/transition";
  import { get } from "svelte/store";
  import type { BandwidthSchedule, Category, ProxyMode, Settings } from "../types";
  import { settings, updateSettings, setProxyMode, setGlobalSpeedLimit, speedLimitLabel } from "../stores/settings";
  import {
    closeSettings,
    demoMode,
    extensionStatus,
    settingsFocus,
    settingsTab,
    showSettings,
    showToast,
    theme,
    setTheme,
    type SettingsTab,
  } from "../stores/ui";
  import * as api from "../api";
  import { focusTrap } from "../utils/focusTrap";
  import { currentMinuteOfDay, effectiveGlobalLimit, scheduleCovers } from "../utils/schedule";
  import { materialize } from "../utils/transitions";
  import BrandMark from "./BrandMark.svelte";
  import Icon from "./Icon.svelte";
  import {
    isEnabled as autostartIsEnabled,
    enable as autostartEnable,
    disable as autostartDisable,
  } from "@tauri-apps/plugin-autostart";

  const TABS: Array<{ key: SettingsTab; label: string; icon: string }> = [
    { key: "general", label: "General", icon: "sliders" },
    { key: "appearance", label: "Appearance", icon: "palette" },
    { key: "network", label: "Network", icon: "globe" },
    { key: "schedule", label: "Schedule", icon: "calendar" },
    { key: "categories", label: "Categories", icon: "folder" },
    { key: "browser", label: "Browser", icon: "extension" },
    { key: "about", label: "About", icon: "info" },
  ];

  const PROXY_MODES: Array<{ key: ProxyMode; label: string; desc: string; icon: string }> = [
    { key: "none", label: "No proxy", desc: "Connect directly and ignore system proxy settings.", icon: "x" },
    { key: "system", label: "System proxy", desc: "Use HTTP_PROXY, HTTPS_PROXY and NO_PROXY.", icon: "bridge" },
    { key: "manual", label: "Manual", desc: "Use one proxy URL for every download.", icon: "sliders" },
  ];

  const THEME_OPTIONS: Array<{
    key: "dark" | "light" | "system";
    label: string;
    icon: string;
    preview: string;
  }> = [
    { key: "dark", label: "Dark", icon: "moon", preview: "dark" },
    { key: "light", label: "Light", icon: "sun", preview: "light" },
    { key: "system", label: "System", icon: "monitor", preview: "system" },
  ];

  let s: Settings | null = null;
  $: s = $settings;
  $: currentTab = TABS.find((t) => t.key === $settingsTab) ?? TABS[0];

  // ── General / autostart ─────────────────────────────────────
  let autostartAvailable = false;
  let autostartEnabled = false;
  let autostartBusy = false;

  async function toggleAutostart() {
    if (!autostartAvailable || autostartBusy) return;
    autostartBusy = true;
    const want = !autostartEnabled;
    try {
      if (want) await autostartEnable();
      else await autostartDisable();
      autostartEnabled = await autostartIsEnabled();
      showToast({
        kind: autostartEnabled === want ? "success" : "error",
        title: autostartEnabled ? "DM will start at login" : "Launch at login disabled",
        duration: 1800,
      });
    } catch (e) {
      showToast({ kind: "error", title: "Couldn't change launch at login", message: String(e) });
    } finally {
      autostartBusy = false;
    }
  }

  // ── Save helper ──────────────────────────────────────────────
  async function save(patch: Partial<Settings>): Promise<boolean> {
    try {
      await updateSettings(patch);
      return true;
    } catch (e) {
      showToast({ kind: "error", title: "Couldn't save settings", message: String(e) });
      return false;
    }
  }

  function setNumberField(
    field: "maxConcurrentDownloads" | "connectionsPerDownload",
    raw: string,
    min: number,
    max: number,
  ) {
    const value = Math.max(min, Math.min(max, Math.round(Number(raw) || min)));
    void save({ [field]: value } as Partial<Settings>);
  }

  // ── Network: proxy + bandwidth ──────────────────────────────
  let proxyUrl = "";
  let proxyUrlInput: HTMLInputElement | null = null;
  let proxyMode: ProxyMode = "system";

  $: if (s) {
    proxyMode = (s.proxyMode ?? "system") as ProxyMode;
    proxyUrl = s.proxy ?? "";
  }

  async function chooseProxyMode(mode: ProxyMode) {
    try {
      await setProxyMode(mode, mode === "manual" ? proxyUrl.trim() || null : null);
      if (mode === "manual") {
        await tick();
        proxyUrlInput?.focus();
      }
    } catch {
      // setProxyMode already reports the failure and reverts.
    }
  }

  async function commitProxyUrl() {
    if (proxyMode !== "manual") return;
    try {
      await setProxyMode("manual", proxyUrl.trim() || null);
    } catch {
      // handled upstream
    }
  }

  let limitMB = "";
  $: if (s) {
    const bytes = s.speedLimitGlobal;
    limitMB = bytes && bytes > 0 ? String(Number((bytes / (1024 * 1024)).toFixed(1))) : "";
  }

  async function applyGlobalLimit(mb: number | null) {
    const bytes = mb == null || mb <= 0 ? null : Math.round(mb * 1024 * 1024);
    try {
      await setGlobalSpeedLimit(bytes);
      limitMB = bytes ? String(Number((bytes / (1024 * 1024)).toFixed(1))) : "";
    } catch {
      // helper reports the failure
    }
  }

  function applyLimitInput() {
    const raw = limitMB.trim();
    if (raw === "") return applyGlobalLimit(null);
    const mb = Number(raw);
    if (!Number.isFinite(mb) || mb < 0) return;
    return applyGlobalLimit(mb);
  }

  // ── Schedule ─────────────────────────────────────────────────
  function pad2(n: number): string {
    return String(n).padStart(2, "0");
  }

  function fmtTime(t: [number, number]): string {
    return `${pad2(t[0])}:${pad2(t[1])}`;
  }

  function clampInt(raw: string, min: number, max: number, fallback: number): number {
    const n = Number(raw);
    if (!Number.isFinite(n)) return fallback;
    return Math.max(min, Math.min(max, Math.round(n)));
  }

  function updateTime(
    which: "scheduleStart" | "scheduleEnd",
    part: 0 | 1,
    raw: string,
  ) {
    if (!s) return;
    const current: [number, number] = [...(s[which] as [number, number])] as [number, number];
    current[part] = clampInt(raw, 0, part === 0 ? 23 : 59, current[part]);
    void save({ [which]: current } as Partial<Settings>);
  }

  $: scheduleSummary = s
    ? s.scheduleStart[0] * 60 + s.scheduleStart[1] > s.scheduleEnd[0] * 60 + s.scheduleEnd[1]
      ? `Runs overnight, ${fmtTime(s.scheduleStart)} → ${fmtTime(s.scheduleEnd)} (local time).`
      : `Runs ${fmtTime(s.scheduleStart)} → ${fmtTime(s.scheduleEnd)} each day (local time).`
    : "";

  // ── Bandwidth schedule ───────────────────────────────────────
  let nowMinute = currentMinuteOfDay();
  let clockTimer: ReturnType<typeof setInterval> | null = null;

  $: bandwidthWindows = (s?.bandwidthSchedules ?? []) as BandwidthSchedule[];
  $: effectiveNow = s
    ? effectiveGlobalLimit(s.speedLimitGlobal, bandwidthWindows, nowMinute)
    : null;
  $: effectiveNowLabel = speedLimitLabel(effectiveNow);
  $: windowActiveNow = bandwidthWindows.some((w) => scheduleCovers(w, nowMinute));

  function limitMBFor(bytes: number | null): string {
    return bytes && bytes > 0 ? String(Number((bytes / (1024 * 1024)).toFixed(1))) : "";
  }

  function setBandwidthTime(
    index: number,
    which: "start" | "end",
    part: 0 | 1,
    raw: string,
  ) {
    if (!s) return;
    const list = (s.bandwidthSchedules ?? []).map((w, i) => {
      if (i !== index) return w;
      const t: [number, number] = [...w[which]] as [number, number];
      const maxHour = which === "end" ? 24 : 23;
      t[part] = clampInt(raw, 0, part === 0 ? maxHour : 59, t[part]);
      return { ...w, [which]: t };
    });
    void save({ bandwidthSchedules: list });
  }

  function setBandwidthLimit(index: number, raw: string) {
    if (!s) return;
    const trimmed = raw.trim();
    const mb = trimmed === "" ? null : Number(trimmed);
    if (mb != null && (!Number.isFinite(mb) || mb < 0)) return;
    const limit = mb == null || mb <= 0 ? null : Math.round(mb * 1024 * 1024);
    const list = (s.bandwidthSchedules ?? []).map((w, i) =>
      i === index ? { ...w, limit } : w,
    );
    void save({ bandwidthSchedules: list });
  }

  function addBandwidthWindow() {
    if (!s) return;
    const list = [
      ...(s.bandwidthSchedules ?? []),
      { start: [18, 0] as [number, number], end: [24, 0] as [number, number], limit: 100 * 1024 * 1024 },
    ];
    void save({ bandwidthSchedules: list });
  }

  function removeBandwidthWindow(index: number) {
    if (!s) return;
    void save({
      bandwidthSchedules: (s.bandwidthSchedules ?? []).filter((_, i) => i !== index),
    });
  }

  // ── Categories ───────────────────────────────────────────────
  async function addCategory() {
    if (!s) return;
    const cats = s.categories.slice();
    cats.push({
      id: "cat-" + Date.now().toString(36),
      name: "New category",
      extensions: [],
      directory: "",
    });
    if (await save({ categories: cats })) {
      showToast({ kind: "info", title: "Category added", duration: 1600 });
    }
  }

  async function updateCategory(id: string, field: keyof Category, value: string) {
    if (!s) return;
    const cats = s.categories.map((c) => {
      if (c.id !== id) return c;
      const next: Category = { ...c };
      if (field === "extensions") {
        next.extensions = value
          .split(",")
          .map((x) => x.trim().replace(/^\./, "").toLowerCase())
          .filter(Boolean);
      } else if (field === "name" || field === "directory") {
        next[field] = value;
      }
      return next;
    });
    await save({ categories: cats });
  }

  async function removeCategory(id: string) {
    if (!s) return;
    if (await save({ categories: s.categories.filter((c) => c.id !== id) })) {
      showToast({ kind: "info", title: "Category removed", duration: 1600 });
    }
  }

  // ── Browser bridge status ────────────────────────────────────
  let probeTimer: ReturnType<typeof setInterval> | null = null;

  async function refreshExtStatus() {
    if (typeof window === "undefined") return;
    if (get(demoMode)) {
      extensionStatus.update((state) => ({
        ...state,
        kind: "offline",
        label: "Preview mode",
        lastActivity: "Desktop engine not connected",
        lastError: null,
      }));
      return;
    }
    try {
      const probe = await api.probeNativeHost();
      extensionStatus.update((state) => ({
        ...state,
        kind: probe.bound ? "ok" : "offline",
        label: probe.bound ? "Ready" : "Not listening",
        port: probe.port,
        lastActivity:
          probe.lastEventUnix > 0
            ? new Date(probe.lastEventUnix * 1000).toLocaleString()
            : "Waiting for the first capture",
        lastError: null,
      }));
    } catch (e) {
      extensionStatus.update((state) => ({
        ...state,
        kind: "error",
        label: "Unavailable",
        lastError: String(e),
      }));
    }
  }

  // ── About ────────────────────────────────────────────────────
  let appVersion = "";
  let engineVersion = "";
  let tauriVersion = "";
  let appInfoError: string | null = null;
  let engineHealth = "";
  let engineBusy = false;

  async function refreshAppInfo() {
    try {
      const info = await api.appInfo();
      appVersion = info.appVersion;
      engineVersion = info.engineVersion;
      tauriVersion = info.tauriVersion;
      appInfoError = null;
    } catch (e) {
      appInfoError = get(demoMode) ? null : String(e);
    }
  }

  async function checkEngine() {
    engineBusy = true;
    try {
      engineHealth = await api.ping();
    } catch {
      engineHealth = "unreachable";
    } finally {
      engineBusy = false;
    }
  }

  onMount(() => {
    clockTimer = setInterval(() => {
      nowMinute = currentMinuteOfDay();
    }, 30_000);
    autostartIsEnabled()
      .then((on) => {
        autostartEnabled = on;
        autostartAvailable = true;
      })
      .catch(() => {
        autostartAvailable = false;
      });
    void refreshAppInfo();
    void refreshExtStatus();
    probeTimer = setInterval(() => {
      if (get(showSettings) && get(settingsTab) === "browser") void refreshExtStatus();
    }, 4000);
  });

  onDestroy(() => {
    if (probeTimer) clearInterval(probeTimer);
    if (clockTimer) clearInterval(clockTimer);
  });

  $: if ($showSettings && $settingsFocus === "proxy-url") {
    settingsFocus.set(null);
    tick().then(() => {
      settingsTab.set("network");
      proxyUrlInput?.focus();
      proxyUrlInput?.select();
    });
  }
</script>

{#if $showSettings}
  <div class="scrim" transition:fade={{ duration: 180 }} role="presentation" on:click={closeSettings}></div>
  <section
    class="settings glass-strong"
    role="dialog"
    aria-modal="true"
    aria-labelledby="settings-title"
    use:focusTrap
    transition:materialize={{ y: 16, duration: 320 }}
  >
    <aside class="nav">
      <div class="nav-brand">
        <BrandMark size={30} />
        <span>Settings</span>
      </div>
      <nav class="tabs" aria-label="Settings sections">
        {#each TABS as tab}
          <button
            class="tab"
            class:active={$settingsTab === tab.key}
            type="button"
            aria-current={$settingsTab === tab.key ? "page" : undefined}
            on:click={() => settingsTab.set(tab.key)}
          >
            <span class="tab-icon"><Icon name={tab.icon} size={17} /></span>
            <span>{tab.label}</span>
          </button>
        {/each}
      </nav>
      <div class="nav-foot">
        <span class="pill">{appVersion ? `DM ${appVersion}` : "Preview mode"}</span>
      </div>
    </aside>

    <div class="main">
      <header class="head">
        <div>
          <h2 id="settings-title">{currentTab.label}</h2>
          <p class="head-sub">
            {#if currentTab.key === "general"}Defaults for new downloads and app behavior.
            {:else if currentTab.key === "appearance"}Choose how DM looks on this device.
            {:else if currentTab.key === "network"}Proxy and bandwidth controls.
            {:else if currentTab.key === "schedule"}Timed downloads and time-of-day bandwidth caps.
            {:else if currentTab.key === "categories"}Auto-route files into folders by extension.
            {:else if currentTab.key === "browser"}Connect the browser extension to DM.
            {:else}Versions, build information and engine health.{/if}
          </p>
        </div>
        <button class="icon-btn sm" type="button" aria-label="Close settings" title="Close" on:click={closeSettings}>
          <Icon name="x" size={16} stroke={2.1} />
        </button>
      </header>

      <div class="content">
        {#if !s}
          <div class="preview-only glass-card">
            <span class="preview-icon"><Icon name="settings" size={24} /></span>
            <h3>Settings need the desktop engine</h3>
            <p class="hint">You're viewing preview data. Run DM through Tauri to load and change real settings.</p>
          </div>
        {:else if $settingsTab === "general"}
          <section class="group">
            <h3>Downloads</h3>
            <div class="row">
              <div class="row-copy">
                <span class="label">Default save location</span>
                <span class="hint">Used when a category doesn't set its own folder.</span>
              </div>
              <input
                class="input compact path-input"
                type="text"
                value={s.defaultDirectory}
                spellcheck="false"
                aria-label="Default save location"
                on:change={(e) => save({ defaultDirectory: e.currentTarget.value })}
              />
            </div>
            <div class="row two">
              <div class="field">
                <label class="field-label" for="max-concurrent">Max concurrent downloads</label>
                <input
                  id="max-concurrent"
                  class="input compact numeric"
                  type="number"
                  min="1"
                  max="32"
                  value={s.maxConcurrentDownloads}
                  on:change={(e) => setNumberField("maxConcurrentDownloads", e.currentTarget.value, 1, 32)}
                />
                <span class="hint">Files transferring at the same time.</span>
              </div>
              <div class="field">
                <label class="field-label" for="connections">Connections per file</label>
                <input
                  id="connections"
                  class="input compact numeric"
                  type="number"
                  min="1"
                  max="32"
                  value={s.connectionsPerDownload}
                  on:change={(e) => setNumberField("connectionsPerDownload", e.currentTarget.value, 1, 32)}
                />
                <span class="hint">Range segments requested in parallel.</span>
              </div>
            </div>
          </section>

          <section class="group">
            <h3>Behavior</h3>
            <div class="row">
              <div class="row-copy">
                <span class="label">Launch at login</span>
                <span class="hint">
                  {#if autostartAvailable}Start DM automatically when you sign in.{:else}Not available in this environment.{/if}
                </span>
              </div>
              <button
                class="switch"
                type="button"
                role="switch"
                aria-label="Launch at login"
                aria-checked={autostartEnabled}
                disabled={!autostartAvailable || autostartBusy}
                on:click={toggleAutostart}
              ></button>
            </div>
            <div class="row">
              <div class="row-copy">
                <span class="label">Close to system tray</span>
                <span class="hint">Keep DM running in the background when the window closes.</span>
              </div>
              <button
                class="switch"
                type="button"
                role="switch"
                aria-label="Close to system tray"
                aria-checked={s.closeToTray}
                on:click={() => save({ closeToTray: !s?.closeToTray })}
              ></button>
            </div>
          </section>

        {:else if $settingsTab === "appearance"}
          <section class="group">
            <h3>Theme</h3>
            <p class="hint">The system option follows your OS appearance, including live changes.</p>
            <div class="theme-grid">
              {#each THEME_OPTIONS as option}
                <button
                  class="theme-card"
                  class:active={$theme === option.key}
                  type="button"
                  aria-pressed={$theme === option.key}
                  on:click={() => setTheme(option.key)}
                >
                  <span class="theme-preview preview-{option.preview}">
                    <span class="pv-side"></span>
                    <span class="pv-body">
                      <span class="pv-title"></span>
                      <span class="pv-row"></span>
                      <span class="pv-row short"></span>
                    </span>
                  </span>
                  <span class="theme-label">
                    <Icon name={option.icon} size={15} />
                    {option.label}
                    {#if $theme === option.key}<span class="theme-check"><Icon name="check" size={14} stroke={2.2} /></span>{/if}
                  </span>
                </button>
              {/each}
            </div>
          </section>

          <section class="group">
            <h3>Material</h3>
            <div class="note-card">
              <span class="note-icon"><Icon name="sparkles" size={18} /></span>
              <div>
                <span class="label">Liquid Glass adapts to your device</span>
                <p class="hint">
                  DM respects Reduce transparency, Increase contrast and Reduce motion from your system
                  preferences. Glass becomes solid when transparency is reduced, and motion becomes a
                  cross-fade when motion is reduced.
                </p>
              </div>
            </div>
          </section>

        {:else if $settingsTab === "network"}
          <section class="group">
            <h3>Proxy</h3>
            <p class="hint">Per-download proxies still override this global choice.</p>
            <div class="proxy-grid">
              {#each PROXY_MODES as mode}
                <button
                  class="proxy-card"
                  class:active={proxyMode === mode.key}
                  type="button"
                  aria-pressed={proxyMode === mode.key}
                  on:click={() => chooseProxyMode(mode.key)}
                >
                  <span class="proxy-icon"><Icon name={mode.icon} size={18} /></span>
                  <span class="proxy-copy">
                    <span class="proxy-name">{mode.label}</span>
                    <span class="proxy-desc">{mode.desc}</span>
                  </span>
                </button>
              {/each}
            </div>
            <div class="field proxy-url-field">
              <label class="field-label" for="proxy-url">Manual proxy URL</label>
              <input
                id="proxy-url"
                bind:this={proxyUrlInput}
                class="input"
                type="text"
                bind:value={proxyUrl}
                placeholder="http://user:pass@host:port or socks5://host:1080"
                autocomplete="off"
                spellcheck="false"
                disabled={proxyMode !== "manual"}
                on:change={commitProxyUrl}
              />
              <span class="hint">
                {#if proxyMode === "manual"}Applies to every download without its own proxy.{:else}Choose Manual to edit this URL.{/if}
              </span>
            </div>
          </section>

          <section class="group">
            <h3>Bandwidth</h3>
            <p class="hint">A ceiling for the whole app. Per-download limits still win.</p>
            <div class="limit-control">
              <div class="preset-row">
                {#each [{ label: "∞", value: null }, { label: "5", value: 5 }, { label: "20", value: 20 }, { label: "50", value: 50 }] as preset}
                  <button
                    class="preset"
                    class:active={preset.value == null ? limitMB === "" : limitMB === String(preset.value)}
                    type="button"
                    on:click={() => applyGlobalLimit(preset.value)}
                  >
                    {preset.label}{#if preset.value != null}<span> MB/s</span>{/if}
                  </button>
                {/each}
              </div>
              <div class="limit-field">
                <input
                  class="input compact numeric"
                  type="text"
                  inputmode="decimal"
                  bind:value={limitMB}
                  placeholder="No limit"
                  aria-label="Global speed limit in MB per second"
                  on:change={applyLimitInput}
                />
                <span class="unit">MB/s</span>
              </div>
            </div>
            <p class="hint">Current cap: <strong>{speedLimitLabel(s.speedLimitGlobal)}</strong>. Applies to running downloads too.</p>
          </section>

        {:else if $settingsTab === "schedule"}
          <section class="group">
            <h3>Timed downloads</h3>
            <div class="row">
              <div class="row-copy">
                <span class="label">Enable scheduler</span>
                <span class="hint">Only allow transfers during the window below (local time).</span>
              </div>
              <button
                class="switch"
                type="button"
                role="switch"
                aria-label="Enable scheduler"
                aria-checked={s.scheduleEnabled}
                on:click={() => save({ scheduleEnabled: !s?.scheduleEnabled })}
              ></button>
            </div>
            <div class="schedule-card">
              <div class="time-group">
                <span class="time-label">From</span>
                <div class="time-inputs">
                  <input
                    class="input compact numeric"
                    type="number"
                    min="0"
                    max="23"
                    value={pad2(s.scheduleStart[0])}
                    aria-label="Schedule start hour"
                    on:change={(e) => updateTime("scheduleStart", 0, e.currentTarget.value)}
                  />
                  <span class="colon">:</span>
                  <input
                    class="input compact numeric"
                    type="number"
                    min="0"
                    max="59"
                    value={pad2(s.scheduleStart[1])}
                    aria-label="Schedule start minute"
                    on:change={(e) => updateTime("scheduleStart", 1, e.currentTarget.value)}
                  />
                </div>
              </div>
              <span class="time-arrow"><Icon name="arrow-right" size={18} /></span>
              <div class="time-group">
                <span class="time-label">To</span>
                <div class="time-inputs">
                  <input
                    class="input compact numeric"
                    type="number"
                    min="0"
                    max="23"
                    value={pad2(s.scheduleEnd[0])}
                    aria-label="Schedule end hour"
                    on:change={(e) => updateTime("scheduleEnd", 0, e.currentTarget.value)}
                  />
                  <span class="colon">:</span>
                  <input
                    class="input compact numeric"
                    type="number"
                    min="0"
                    max="59"
                    value={pad2(s.scheduleEnd[1])}
                    aria-label="Schedule end minute"
                    on:change={(e) => updateTime("scheduleEnd", 1, e.currentTarget.value)}
                  />
                </div>
              </div>
            </div>
            <div class="schedule-summary">
              <span class="summary-icon"><Icon name={s.scheduleEnabled ? "clock" : "pause"} size={17} /></span>
              <span>{s.scheduleEnabled ? scheduleSummary : "Scheduler is off. Downloads run at any time."}</span>
            </div>
          </section>

          <section class="group">
            <div class="group-head">
              <div>
                <h3>Bandwidth schedule</h3>
                <p class="hint">
                  Override the global speed limit during local-time windows. Empty limit = unlimited;
                  overlapping windows use the strictest cap; outside them the global limit applies.
                </p>
              </div>
              <button class="btn btn-sm" type="button" on:click={addBandwidthWindow}>
                <Icon name="plus" size={14} stroke={2.2} />
                Add window
              </button>
            </div>

            {#if bandwidthWindows.length === 0}
              <div class="empty-note glass-card">
                <Icon name="sliders" size={20} />
                <span>No bandwidth windows. The global speed limit applies all day.</span>
              </div>
            {:else}
              <div class="bw-list">
                {#each bandwidthWindows as w, i}
                  <div class="bw-row">
                    <div class="time-group">
                      <span class="time-label">From</span>
                      <div class="time-inputs">
                        <input
                          class="input compact numeric"
                          type="number"
                          min="0"
                          max="23"
                          value={pad2(w.start[0])}
                          aria-label={`Bandwidth window ${i + 1} start hour`}
                          on:change={(e) => setBandwidthTime(i, "start", 0, e.currentTarget.value)}
                        />
                        <span class="colon">:</span>
                        <input
                          class="input compact numeric"
                          type="number"
                          min="0"
                          max="59"
                          value={pad2(w.start[1])}
                          aria-label={`Bandwidth window ${i + 1} start minute`}
                          on:change={(e) => setBandwidthTime(i, "start", 1, e.currentTarget.value)}
                        />
                      </div>
                    </div>
                    <span class="time-arrow"><Icon name="arrow-right" size={16} /></span>
                    <div class="time-group">
                      <span class="time-label">To</span>
                      <div class="time-inputs">
                        <input
                          class="input compact numeric"
                          type="number"
                          min="0"
                          max="24"
                          value={pad2(w.end[0])}
                          aria-label={`Bandwidth window ${i + 1} end hour`}
                          on:change={(e) => setBandwidthTime(i, "end", 0, e.currentTarget.value)}
                        />
                        <span class="colon">:</span>
                        <input
                          class="input compact numeric"
                          type="number"
                          min="0"
                          max="59"
                          value={pad2(w.end[1])}
                          aria-label={`Bandwidth window ${i + 1} end minute`}
                          on:change={(e) => setBandwidthTime(i, "end", 1, e.currentTarget.value)}
                        />
                      </div>
                    </div>
                    <div class="limit-field">
                      <input
                        class="input compact numeric"
                        type="number"
                        min="0"
                        step="any"
                        value={limitMBFor(w.limit)}
                        placeholder="Unlimited"
                        aria-label={`Bandwidth window ${i + 1} limit in MB per second`}
                        on:change={(e) => setBandwidthLimit(i, e.currentTarget.value)}
                      />
                      <span class="limit-unit">MB/s</span>
                    </div>
                    <button
                      class="icon-btn sm plain"
                      type="button"
                      aria-label={`Remove bandwidth window ${i + 1}`}
                      title="Remove window"
                      on:click={() => removeBandwidthWindow(i)}
                    >
                      <Icon name="x" size={14} />
                    </button>
                  </div>
                {/each}
              </div>
            {/if}

            <div class="schedule-summary">
              <span class="summary-icon"><Icon name="sliders" size={17} /></span>
              <span>
                Right now: {effectiveNowLabel}{windowActiveNow ? " · from a bandwidth window" : ""}.
              </span>
            </div>
          </section>

        {:else if $settingsTab === "categories"}
          <section class="group">
            <div class="group-head">
              <div>
                <h3>Categories</h3>
                <p class="hint">Auto-route new downloads into folders by file extension.</p>
              </div>
              <button class="btn btn-sm" type="button" on:click={addCategory}>
                <Icon name="plus" size={14} stroke={2.2} />
                Add category
              </button>
            </div>
            {#if s.categories.length === 0}
              <div class="empty-note glass-card">
                <Icon name="folder" size={20} />
                <span>No categories yet. Add one to route files automatically.</span>
              </div>
            {:else}
              <div class="category-list">
                {#each s.categories as c (c.id)}
                  <div class="category-card">
                    <div class="cat-head">
                      <span class="cat-icon"><Icon name="folder" size={17} /></span>
                      <input
                        class="input compact cat-name"
                        type="text"
                        value={c.name}
                        placeholder="Category name"
                        aria-label="Category name"
                        on:change={(e) => updateCategory(c.id, "name", e.currentTarget.value)}
                      />
                      <button
                        class="icon-btn sm plain danger"
                        type="button"
                        aria-label={`Delete ${c.name || "category"}`}
                        title="Delete category"
                        on:click={() => removeCategory(c.id)}
                      >
                        <Icon name="trash" size={15} />
                      </button>
                    </div>
                    <div class="cat-fields">
                      <label class="field">
                        <span class="field-label">Extensions</span>
                        <input
                          class="input compact"
                          type="text"
                          value={c.extensions.join(", ")}
                          placeholder="mp4, mkv, webm"
                          spellcheck="false"
                          on:change={(e) => updateCategory(c.id, "extensions", e.currentTarget.value)}
                        />
                      </label>
                      <label class="field">
                        <span class="field-label">Save directory</span>
                        <input
                          class="input compact"
                          type="text"
                          value={c.directory}
                          placeholder="Leave empty for the default location"
                          spellcheck="false"
                          on:change={(e) => updateCategory(c.id, "directory", e.currentTarget.value)}
                        />
                      </label>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </section>

        {:else if $settingsTab === "browser"}
          <section class="group">
            <h3>Browser bridge</h3>
            <p class="hint">The extension forwards links and page media to DM. Nothing downloads until you confirm the capture.</p>
            <div class="status-card">
              <div class="status-row">
                <span class="status-k">Listener</span>
                <span class="status-pill kind-{$extensionStatus.kind}">
                  <span class="dot"></span>{$extensionStatus.label}
                </span>
              </div>
              <div class="status-row">
                <span class="status-k">Listening port</span>
                <span class="status-v mono">127.0.0.1:{$extensionStatus.port}</span>
              </div>
              <div class="status-row">
                <span class="status-k">Last activity</span>
                <span class="status-v">{$extensionStatus.lastActivity}</span>
              </div>
              {#if $extensionStatus.lastError}
                <div class="status-row">
                  <span class="status-k">Error</span>
                  <span class="status-v danger">{$extensionStatus.lastError}</span>
                </div>
              {/if}
            </div>
          </section>

          <details class="install">
            <summary>
              <span class="summary-title"><Icon name="globe" size={17} /> Chromium browsers</span>
              <span class="summary-hint">Chrome, Edge, Brave, Arc, Vivaldi, Opera</span>
            </summary>
            <ol class="steps">
              <li>Download <code>dm-grabber-&lt;version&gt;.zip</code> from the latest release and unzip it.</li>
              <li>Open <code>chrome://extensions</code> (or your browser's equivalent).</li>
              <li>Enable <strong>Developer mode</strong>, choose <strong>Load unpacked</strong>, then pick the unzipped folder.</li>
              <li>The extension reconnects to DM automatically over <code>ws://127.0.0.1:9157</code>. No native host is needed.</li>
            </ol>
          </details>

          <details class="install">
            <summary>
              <span class="summary-title"><Icon name="extension" size={17} /> Firefox 109+</span>
              <span class="summary-hint">Requires the native-messaging shim</span>
            </summary>
            <ol class="steps">
              <li>Build the host: <code>cargo build -p dm-native-host --release</code>.</li>
              <li>
                Copy <code>browser-extension/com.app.dm.native.firefox.json</code> to
                <code>~/.mozilla/native-messaging-hosts/com.app.dm.native.json</code> and point
                <code>path</code> at the binary.
              </li>
              <li>Open <code>about:debugging#/runtime/this-firefox</code>, choose <strong>Load Temporary Add-on…</strong>, and select <code>browser-extension/manifest.json</code>.</li>
              <li>For a permanent install, package the <code>.xpi</code> and add it through <code>about:addons</code>.</li>
            </ol>
          </details>
          <p class="hint">Long instructions live in <code>browser-extension/INSTALL.md</code>.</p>

        {:else if $settingsTab === "about"}
          <section class="group about">
            <div class="about-hero">
              <BrandMark size={56} />
              <div>
                <h3>DM Download Manager</h3>
                <p class="hint">Segmented downloads, media capture and a native browser bridge — built with Tauri 2 and Svelte.</p>
              </div>
            </div>
            <div class="about-grid">
              <div class="about-item">
                <span class="k">Version</span>
                <span class="v mono">{appVersion || "—"}</span>
              </div>
              <div class="about-item">
                <span class="k">Engine</span>
                <span class="v mono">dm-engine {engineVersion || "—"}</span>
              </div>
              <div class="about-item">
                <span class="k">Tauri runtime</span>
                <span class="v mono">{tauriVersion || "—"}</span>
              </div>
              <div class="about-item">
                <span class="k">Frontend</span>
                <span class="v">Svelte 4 + Vite</span>
              </div>
            </div>
            {#if appInfoError}
              <div class="note-card error">
                <span class="note-icon"><Icon name="alert" size={18} /></span>
                <div>
                  <span class="label">Build information unavailable</span>
                  <p class="hint">{appInfoError}</p>
                </div>
              </div>
            {/if}
            <div class="row health-row">
              <div class="row-copy">
                <span class="label">Engine health</span>
                <span class="hint">
                  {#if engineHealth}Last check: <code>{engineHealth}</code>{:else}Round-trip to the local download engine.{/if}
                </span>
              </div>
              <button class="btn btn-sm" type="button" disabled={engineBusy} on:click={checkEngine}>
                {engineBusy ? "Checking…" : "Check engine"}
              </button>
            </div>
          </section>
        {/if}
      </div>
    </div>
  </section>
{/if}

<style>
  .settings {
    position: fixed;
    inset: 0;
    margin: auto;
    z-index: calc(var(--z-modal) + 1);
    display: grid;
    grid-template-columns: 216px minmax(0, 1fr);
    width: min(980px, calc(100vw - 40px));
    height: min(690px, calc(100vh - 40px));
    border-radius: var(--radius-sheet);
    overflow: hidden;
    transform-origin: top right;
  }

  .nav {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 18px 10px 14px;
    border-right: 1px solid var(--divider);
    background: linear-gradient(180deg, var(--control-bg), transparent 78%);
  }

  .nav-brand {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 2px 10px 16px;
    color: var(--text-primary);
    font-family: var(--font-display);
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: -0.015em;
  }

  .tabs {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .tab {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    min-height: 38px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 12px;
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-md);
    font-weight: 500;
    text-align: left;
    transition:
      background var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out),
      border-color var(--duration-fast) var(--ease-out),
      box-shadow var(--duration-fast) var(--ease-out);
  }

  .tab:hover {
    background: var(--control-sheen), var(--control-bg);
    color: var(--text-primary);
    box-shadow: inset 0 1px 0 var(--control-highlight);
  }

  .tab.active {
    border-color: var(--glass-border);
    background:
      radial-gradient(130% 160% at 8% 0%, var(--accent-soft-strong), transparent 60%),
      var(--glass-sheen), var(--control-bg-hover);
    color: var(--text-primary);
    box-shadow: inset 0 1px 0 var(--control-highlight),
      0 8px 20px -16px var(--accent-glow);
  }

  .tab-icon {
    display: grid;
    place-items: center;
    color: var(--text-tertiary);
  }

  .tab.active .tab-icon {
    color: var(--accent);
  }

  .nav-foot {
    padding: 12px 10px 0;
  }

  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    padding: 24px 26px 16px;
    border-bottom: 1px solid var(--divider);
  }

  .head h2 {
    font-size: var(--text-3xl);
  }

  .head-sub {
    margin-top: 5px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    line-height: 1.45;
  }

  .content {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 20px 26px 28px;
  }

  .group {
    margin-bottom: 26px;
  }

  .group h3 {
    margin-bottom: 4px;
    font-size: var(--text-lg);
  }

  .group > .hint {
    margin-bottom: 12px;
  }

  .group-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    margin-bottom: 12px;
  }

  .group-head .hint {
    margin-top: 4px;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    padding: 13px 0;
    border-bottom: 1px solid var(--divider);
  }

  .row:last-child {
    border-bottom: 0;
  }

  .row.two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-items: start;
    border-bottom: 0;
  }

  .row-copy {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .label {
    color: var(--text-primary);
    font-size: var(--text-md);
    font-weight: 600;
  }

  .path-input {
    flex: 0 1 330px;
    min-width: 180px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 7px;
    min-width: 0;
  }

  .theme-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
    margin-top: 12px;
  }

  .theme-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border: 1px solid var(--control-border);
    border-radius: 18px;
    background: var(--control-bg);
    color: var(--text-primary);
    text-align: left;
    transition:
      border-color var(--duration-fast) var(--ease-out),
      background var(--duration-fast) var(--ease-out),
      transform var(--duration-fast) var(--ease-out);
  }

  .theme-card:hover {
    border-color: var(--control-border-hover);
    background: var(--control-bg-hover);
  }

  .theme-card:active {
    transform: scale(0.985);
  }

  .theme-card.active {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .theme-preview {
    display: flex;
    width: 100%;
    height: 76px;
    border: 1px solid var(--divider);
    border-radius: 12px;
    overflow: hidden;
  }

  .preview-dark {
    background: #0a1120;
  }

  .preview-light {
    background: #f4f7ff;
  }

  .preview-system {
    background: linear-gradient(135deg, #f4f7ff 50%, #0a1120 50%);
  }

  .pv-side {
    width: 24%;
    background: rgba(255, 255, 255, 0.12);
  }

  .preview-light .pv-side {
    background: rgba(18, 42, 86, 0.1);
  }

  .pv-body {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
    padding: 10px;
  }

  .pv-title,
  .pv-row {
    display: block;
    height: 7px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.28);
  }

  .pv-title {
    width: 55%;
    height: 9px;
    background: rgba(124, 220, 255, 0.65);
  }

  .pv-row {
    width: 82%;
    background: rgba(255, 255, 255, 0.14);
  }

  .pv-row.short {
    width: 62%;
  }

  .preview-light .pv-title {
    background: #0067d9;
  }

  .preview-light .pv-row {
    background: rgba(18, 42, 86, 0.16);
  }

  .preview-system .pv-row {
    background: rgba(124, 220, 255, 0.25);
  }

  .theme-label {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 2px 1px;
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .theme-check {
    display: grid;
    place-items: center;
    margin-left: auto;
    color: var(--accent);
  }

  .note-card {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 13px 14px;
    border: 1px solid var(--divider);
    border-radius: 16px;
    background: var(--control-bg);
  }

  .note-card.error {
    margin-top: 14px;
    background: var(--danger-soft);
    border-color: transparent;
  }

  .note-card.error .label,
  .note-card.error .hint {
    color: var(--danger);
  }

  .note-icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 10px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .note-card.error .note-icon {
    background: transparent;
    color: var(--danger);
  }

  .note-card .hint {
    margin-top: 3px;
  }

  .proxy-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 9px;
    margin-top: 12px;
  }

  .proxy-card {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 12px;
    border: 1px solid var(--control-border);
    border-radius: 16px;
    background: var(--control-bg);
    color: var(--text-primary);
    text-align: left;
    transition:
      border-color var(--duration-fast) var(--ease-out),
      background var(--duration-fast) var(--ease-out),
      transform var(--duration-fast) var(--ease-out);
  }

  .proxy-card:hover {
    border-color: var(--control-border-hover);
    background: var(--control-bg-hover);
  }

  .proxy-card:active {
    transform: scale(0.985);
  }

  .proxy-card.active {
    border-color: var(--accent);
    background: var(--accent-soft);
    box-shadow: 0 0 0 3px var(--accent-soft);
  }

  .proxy-icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 10px;
    background: var(--control-bg);
    color: var(--text-secondary);
  }

  .proxy-card.active .proxy-icon {
    background: var(--accent-soft-strong);
    color: var(--accent);
  }

  .proxy-copy {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }

  .proxy-name {
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .proxy-desc {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    line-height: 1.35;
  }

  .proxy-url-field {
    margin-top: 16px;
  }

  .limit-control {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin: 12px 0 8px;
  }

  .preset-row {
    display: flex;
    gap: 4px;
    padding: 3px;
    border: 1px solid var(--control-border);
    border-radius: var(--radius-pill);
    background: var(--control-bg);
  }

  .preset {
    height: 28px;
    padding: 0 11px;
    border: 0;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-xs);
    font-weight: 600;
    transition:
      background var(--duration-fast) var(--ease-out),
      color var(--duration-fast) var(--ease-out);
  }

  .preset:hover {
    color: var(--text-primary);
  }

  .preset.active {
    background: var(--accent-soft-strong);
    color: var(--accent);
  }

  .preset span {
    color: var(--text-tertiary);
    font-weight: 500;
  }

  .limit-field {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .limit-field .input {
    width: 100px;
  }

  .unit {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
  }

  .schedule-card {
    display: flex;
    align-items: flex-end;
    justify-content: center;
    gap: 18px;
    margin-top: 14px;
    padding: 20px;
    border: 1px solid var(--divider);
    border-radius: 20px;
    background: var(--control-bg);
  }

  .time-group {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 7px;
  }

  .time-label {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    font-weight: 600;
  }

  .time-inputs {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .time-inputs .input {
    width: 54px;
    height: 42px;
    padding: 0;
    text-align: center;
    font-size: var(--text-xl);
    font-weight: 600;
    border-radius: 13px;
  }

  .colon {
    color: var(--text-tertiary);
    font-size: var(--text-xl);
    font-weight: 600;
  }

  .time-arrow {
    display: grid;
    place-items: center;
    height: 42px;
    color: var(--text-tertiary);
  }

  .schedule-summary {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-top: 12px;
    padding: 10px 12px;
    border-radius: 14px;
    background: var(--accent-soft);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .summary-icon {
    color: var(--accent);
  }

  .bw-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .bw-row {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 10px 14px;
    padding: 12px 14px;
    border: 1px solid var(--divider);
    border-radius: 18px;
    background: var(--control-bg);
  }

  .bw-row .time-inputs .input {
    height: 36px;
    font-size: var(--text-sm);
    border-radius: 10px;
  }

  .bw-row .time-label {
    text-align: left;
  }

  .bw-row .time-group {
    align-items: flex-start;
  }

  .bw-row .limit-field {
    margin-left: auto;
  }

  .bw-row .limit-field .input {
    width: 92px;
    height: 36px;
  }

  .limit-unit {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
  }

  .empty-note {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 18px;
    border-radius: 18px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .category-list {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .category-card {
    padding: 11px 12px 12px;
    border: 1px solid var(--divider);
    border-radius: 18px;
    background: var(--control-bg);
  }

  .cat-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .cat-icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 10px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .cat-name {
    flex: 1;
    min-width: 0;
    border-color: transparent;
    background: transparent;
    font-weight: 600;
  }

  .cat-name:hover {
    border-color: var(--control-border);
    background: var(--field-bg);
  }

  .cat-fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
    margin-top: 9px;
    padding-left: 38px;
  }

  .status-card {
    display: flex;
    flex-direction: column;
    margin-top: 12px;
    border: 1px solid var(--divider);
    border-radius: 18px;
    background: var(--control-bg);
    overflow: hidden;
  }

  .status-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 11px 14px;
    border-bottom: 1px solid var(--divider);
  }

  .status-row:last-child {
    border-bottom: 0;
  }

  .status-k {
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: 500;
  }

  .status-v {
    color: var(--text-primary);
    font-size: var(--text-sm);
    max-width: 65%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status-v.danger {
    color: var(--danger);
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .status-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border-radius: var(--radius-pill);
    background: var(--control-bg);
    color: var(--text-secondary);
    font-size: var(--text-2xs);
    font-weight: 600;
  }

  .status-pill .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
  }

  .status-pill.kind-ok {
    background: var(--success-soft);
    color: var(--success);
  }

  .status-pill.kind-offline {
    background: var(--warning-soft);
    color: var(--warning);
  }

  .status-pill.kind-error {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .install {
    margin-bottom: 10px;
    border: 1px solid var(--divider);
    border-radius: 18px;
    background: var(--control-bg);
    overflow: hidden;
  }

  .install summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 13px 14px;
    cursor: pointer;
    list-style: none;
    user-select: none;
  }

  .install summary::-webkit-details-marker {
    display: none;
  }

  .summary-title {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .summary-hint {
    color: var(--text-tertiary);
    font-size: var(--text-xs);
    text-align: right;
  }

  .install[open] summary {
    border-bottom: 1px solid var(--divider);
  }

  .steps {
    margin: 0;
    padding: 13px 14px 14px 32px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    line-height: 1.7;
  }

  .steps li + li {
    margin-top: 5px;
  }

  code {
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--control-bg);
    color: var(--text-primary);
    font-size: var(--text-2xs);
  }

  .about-hero {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px;
    border: 1px solid var(--divider);
    border-radius: 20px;
    background: var(--control-bg);
  }

  .about-hero h3 {
    margin-bottom: 4px;
    font-size: var(--text-xl);
  }

  .about-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px 18px;
    margin-top: 18px;
  }

  .about-item {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .about-item .k {
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
    font-weight: 600;
  }

  .about-item .v {
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  .health-row {
    margin-top: 18px;
    padding-top: 14px;
    border-top: 1px solid var(--divider);
  }

  .preview-only {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 40px 20px;
    border-radius: 22px;
    text-align: center;
  }

  .preview-icon {
    display: grid;
    place-items: center;
    width: 50px;
    height: 50px;
    margin-bottom: 12px;
    border-radius: 16px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .preview-only h3 {
    margin-bottom: 5px;
  }

  @media (max-width: 900px) {
    .settings {
      grid-template-columns: 180px minmax(0, 1fr);
    }

    .proxy-grid {
      grid-template-columns: 1fr;
    }

    .proxy-card {
      align-items: center;
    }
  }

  @media (max-width: 720px) {
    .settings {
      grid-template-columns: 1fr;
      width: calc(100vw - 24px);
      height: calc(100vh - 24px);
    }

    .nav {
      padding: 12px;
      border-right: 0;
      border-bottom: 1px solid var(--divider);
    }

    .nav-brand,
    .nav-foot {
      display: none;
    }

    .tabs {
      flex-direction: row;
      overflow-x: auto;
      overflow-y: hidden;
    }

    .tab {
      flex: none;
      width: auto;
    }

    .head,
    .content {
      padding-left: 18px;
      padding-right: 18px;
    }

    .row,
    .row.two {
      grid-template-columns: 1fr;
      flex-direction: column;
      align-items: stretch;
    }

    .theme-grid {
      grid-template-columns: 1fr;
    }

    .cat-fields,
    .about-grid {
      grid-template-columns: 1fr;
    }

    .cat-fields {
      padding-left: 0;
    }

    .summary-hint {
      display: none;
    }
  }
</style>
