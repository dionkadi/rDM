<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { get } from "svelte/store";
  import { flip } from "svelte/animate";
  import { fade } from "svelte/transition";
  import { readText } from "@tauri-apps/plugin-clipboard-manager";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import TopBar from "./lib/components/TopBar.svelte";
  import AddComposer from "./lib/components/AddComposer.svelte";
  import ActivityCard from "./lib/components/ActivityCard.svelte";
  import DownloadCard from "./lib/components/DownloadCard.svelte";
  import HistoryView from "./lib/components/HistoryView.svelte";
  import EmptyState from "./lib/components/EmptyState.svelte";
  import SelectionBar from "./lib/components/SelectionBar.svelte";
  import SettingsSheet from "./lib/components/SettingsSheet.svelte";
  import CommandPalette from "./lib/components/CommandPalette.svelte";
  import CaptureSheet from "./lib/components/CaptureSheet.svelte";
  import AuthSheet from "./lib/components/AuthSheet.svelte";
  import ToastStack from "./lib/components/ToastStack.svelte";
  import Icon from "./lib/components/Icon.svelte";
  import { authTarget } from "./lib/components/authTarget";
  import * as api from "./lib/api";
  import {
    downloads,
    captureQueue,
    counts,
    refreshDownloads,
    pauseDownload,
    resumeDownload,
    cancelDownload,
    removeDownload,
    setDownloadSpeedLimit,
    setDownloadPriority,
    bulkPause,
    bulkResume,
    bulkRemove,
    bulkTrash,
    bulkSetLimit,
    reorderDownloads,
    startSpeedMonitor,
    stopSpeedMonitor,
    startEventListener,
    stopEventListener,
  } from "./lib/stores/downloads";
  import { settings, loadSettings, setProxyMode } from "./lib/stores/settings";
  import {
    historyEntries,
    historyLoading,
    historyError,
    loadHistory,
  } from "./lib/stores/history";
  import {
    activeFilter,
    searchQuery,
    showSettings,
    showCommandPalette,
    clipboardUrl,
    dragActive,
    demoMode,
    showToast,
    selectedIds,
    hasSelection,
    selectAll,
    clearSelection,
    lastSelectedId,
    selectOne,
    toggleSelect,
    selectRange,
    openSettings,
    closeSettings,
    FILTER_LABELS,
    type FilterKey,
  } from "./lib/stores/ui";
  import { addDownloadFromUrl, addLocalFilesFromPaths } from "./lib/actions/addDownload";
  import { seedDemo, startDemoSimulation } from "./lib/demo";
  import { filterHistory } from "./lib/utils/history";
  import {
    fmtBytes,
    filenameFromUrl,
    localPathsFromDrop,
    localSourceKey,
    splitUrls,
    truncate,
  } from "./lib/utils/formatters";
  import { inert } from "./lib/utils/inert";
  import { startGlassLight } from "./lib/utils/glassLight";
  import type { Download, HistoryEntry, ToolInfo } from "./lib/types";

  let isMac = false;
  let composer: AddComposer | undefined;
  let topbar: TopBar | undefined;
  let ffmpegState: ToolInfo | null = null;
  let clipTimer: ReturnType<typeof setInterval> | null = null;
  let stopDemoSim: (() => void) | null = null;
  let dragDepth = 0;
  let unlistenDragDrop: (() => void) | null = null;
  let stopGlassLight: (() => void) | null = null;
  let rowAnnouncement = "";
  // The same drop can arrive twice (Tauri's native file-drop event and
  // the webview's HTML5 drop). The first one imports; the second is
  // ignored within this window.
  let lastLocalImport = { key: "", at: 0 };

  $: query = $searchQuery.trim();
  $: isHistory = $activeFilter === "history";
  $: visible = isHistory ? [] : filterDownloads($downloads, $activeFilter, query);
  $: visibleIds = visible.map((d) => d.id);
  $: historyVisible = isHistory ? filterHistory($historyEntries, query) : [];
  $: if (isHistory) {
    // Load on entering the view and reload when a download completes
    // while it is open (`$counts.completed` is the dependency). Defer
    // past this update pass: loadHistory() writes stores, and a store
    // update made synchronously inside a reactive statement is dropped
    // by Svelte (its dirty bits are reset before the next reactive run).
    void $counts.completed;
    queueMicrotask(() => void loadHistory());
  }
  $: anyModalOpen =
    $showSettings ||
    $showCommandPalette ||
    $captureQueue.length > 0 ||
    $authTarget !== null;

  $: viewTitle = isHistory ? "History" : query ? "Search" : FILTER_LABELS[$activeFilter];
  $: viewSubtitle = isHistory
    ? historySubtitle($historyLoading, $historyError, historyVisible.length, $historyEntries.length, query)
    : buildSubtitle($downloads.length, $counts.active, visible.length, query, $activeFilter);

  let emptyIcon = "inbox";
  let emptyTitle = "";
  let emptyMessage = "";
  let emptyHints: Array<{ key: string; label: string }> = [];
  let emptyPrimaryLabel = "";
  let emptyPrimaryIcon = "plus";
  let emptyPrimary: (() => void) | null = null;
  let emptySecondaryLabel = "";
  let emptySecondary: (() => void) | null = null;

  $: if (visible.length === 0) {
    if (query) {
      emptyIcon = "search";
      emptyTitle = "No matches";
      emptyMessage = `No downloads match “${query}”. Try a shorter name or clear the search.`;
      emptyHints = [];
      emptyPrimaryLabel = "Clear search";
      emptyPrimaryIcon = "x";
      emptyPrimary = clearSearch;
      emptySecondaryLabel = $activeFilter !== "all" ? "Show all downloads" : "";
      emptySecondary = $activeFilter !== "all" ? showAll : null;
    } else if ($downloads.length === 0) {
      emptyIcon = "inbox";
      emptyTitle = "Nothing queued yet";
      emptyMessage = "Paste a link in the composer above, or drop one anywhere in the window. DM will take it from there.";
      emptyHints = [
        { key: isMac ? "⌘N" : "Ctrl N", label: "add a link" },
        { key: "/", label: "search" },
        { key: "drop", label: "any link" },
      ];
      emptyPrimaryLabel = "Add a download";
      emptyPrimaryIcon = "plus";
      emptyPrimary = focusComposer;
      emptySecondaryLabel = "";
      emptySecondary = null;
    } else {
      emptyIcon = "layers";
      emptyTitle = "Nothing in this view";
      emptyMessage = `There are no ${FILTER_LABELS[$activeFilter].toLowerCase()} downloads right now.`;
      emptyHints = [];
      emptyPrimaryLabel = "Show all downloads";
      emptyPrimaryIcon = "layers";
      emptyPrimary = showAll;
      emptySecondaryLabel = "Add a download";
      emptySecondary = focusComposer;
    }
  }

  // ── Derived filtering ───────────────────────────────────────
  function filterDownloads(list: Download[], f: FilterKey, q: string): Download[] {
    let out = list;
    if (f !== "all") out = out.filter((d) => matchFilter(d, f));
    if (q) {
      const lower = q.toLowerCase();
      out = out.filter((d) => (d.filename || d.url).toLowerCase().includes(lower));
    }
    return out;
  }

  function matchFilter(d: Download, f: FilterKey): boolean {
    switch (f) {
      case "active":
        return d.status === "downloading" || d.status === "connecting";
      case "queued":
        return d.status === "queued" || d.status === "scheduled";
      case "paused":
        return d.status === "paused";
      case "completed":
        return d.status === "completed";
      case "error":
        return d.status === "error";
      case "video":
      case "audio":
      case "archive":
      case "document":
      case "image":
      case "binary":
        return isFileType(d, f);
      default:
        return true;
    }
  }

  function isFileType(d: Download, kind: string): boolean {
    const ext = (d.filename || d.url).split(".").pop()?.toLowerCase() || "";
    const map: Record<string, string[]> = {
      video: ["mp4", "mkv", "webm", "mov", "avi", "flv", "m3u8", "ts"],
      audio: ["mp3", "wav", "flac", "ogg", "aac", "m4a"],
      archive: ["zip", "rar", "7z", "gz", "tar", "tgz", "bz2", "xz"],
      document: ["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "rtf"],
      image: ["jpg", "jpeg", "png", "gif", "webp", "svg", "bmp"],
      binary: ["exe", "msi", "appimage", "deb", "rpm", "apk", "iso", "img", "dmg"],
    };
    return (map[kind] || []).includes(ext);
  }

  function downloadWord(n: number): string {
    return n === 1 ? "download" : "downloads";
  }

  function resultWord(n: number): string {
    return n === 1 ? "result" : "results";
  }

  function buildSubtitle(total: number, active: number, shown: number, q: string, f: FilterKey): string {
    if (q) return `${shown} ${resultWord(shown)} for “${q}”`;
    if (total === 0) return "No downloads yet";
    if (f === "all") return `${total} ${downloadWord(total)}${active > 0 ? ` · ${active} active` : ""}`;
    return `${shown} ${downloadWord(shown)} in ${FILTER_LABELS[f].toLowerCase()}`;
  }

  function historySubtitle(
    loading: boolean,
    error: string | null,
    shown: number,
    total: number,
    q: string,
  ): string {
    if (error) return "Couldn't load history";
    if (loading && total === 0) return "Loading…";
    if (q) return `${shown} ${resultWord(shown)} in history`;
    return `${total} completed ${downloadWord(total)} archived`;
  }

  function clearSearch() {
    searchQuery.set("");
  }

  function showAll() {
    activeFilter.set("all");
  }

  function focusComposer() {
    composer?.focusInput();
  }

  // ── Row selection / reorder ─────────────────────────────────
  function onRowSelect(e: CustomEvent<{ id: string; shift: boolean; ctrlOrMeta: boolean }>) {
    const { id, shift, ctrlOrMeta } = e.detail;
    if (shift) {
      const isInSel = (get(selectedIds) as Set<string>).has(id);
      selectRange(visibleIds, get(lastSelectedId), id, !isInSel);
    } else if (ctrlOrMeta) {
      toggleSelect(id);
    } else {
      clearSelection();
      selectOne(id);
    }
  }

  async function moveRow(fromPos: number, toPos: number) {
    if (fromPos < 0 || fromPos >= visibleIds.length) return;
    if (toPos < 0 || toPos >= visibleIds.length) return;
    if (fromPos === toPos) return;
    const label = visible[fromPos]?.filename || visible[fromPos]?.url || "item";
    const count = visibleIds.length;
    const next = visibleIds.slice();
    const [moved] = next.splice(fromPos, 1);
    next.splice(Math.max(0, Math.min(toPos, next.length)), 0, moved);
    try {
      await reorderDownloads(next);
      rowAnnouncement = `Moved ${label} to position ${toPos + 1} of ${count}`;
    } catch (err) {
      showToast({ kind: "error", title: "Couldn't reorder", message: String(err) });
    }
  }

  /** Queue a history entry again. HTTP entries go through the normal
   *  add path; local imports reuse the file-import command. */
  async function onHistoryRedownload(e: CustomEvent<{ entry: HistoryEntry }>) {
    const entry = e.detail.entry;
    try {
      if (entry.url.startsWith("file://")) {
        const result = await addLocalFilesFromPaths([entry.url]);
        if (result.added.length === 0) {
          throw new Error(result.errors[0] ?? "The local file could not be imported.");
        }
        showToast({
          kind: "success",
          title: "File imported",
          message: result.added[0].filename,
        });
      } else {
        await addDownloadFromUrl({ url: entry.url, category: entry.category ?? null });
        showToast({
          kind: "success",
          title: "Download added",
          message: entry.filename || entry.url,
        });
      }
      activeFilter.set("all");
    } catch (err) {
      showToast({ kind: "error", title: "Couldn't re-download", message: String(err) });
    }
  }

  // ── Single-row actions ──────────────────────────────────────
  type RowAction = {
    type: string;
    id: string;
    limit?: number | null;
    priority?: number;
  };

  async function onAction(e: CustomEvent<RowAction>) {
    const { type, id, limit, priority } = e.detail;
    const d = $downloads.find((x) => x.id === id);

    if ($demoMode) {
      if (type === "pause" || type === "resume" || type === "cancel") {
        downloads.update((list) =>
          list.map((row) => {
            if (row.id !== id) return row;
            if (type === "pause") return { ...row, status: "paused" as const };
            if (type === "resume") return { ...row, status: "downloading" as const };
            return { ...row, status: "canceled" as const };
          }),
        );
        return;
      }
      if (type === "set-limit") {
        downloads.update((list) => list.map((row) => (row.id === id ? { ...row, speedLimit: limit ?? null } : row)));
        return;
      }
      if (type === "set-priority") {
        downloads.update((list) => list.map((row) => (row.id === id ? { ...row, priority: priority ?? 1 } : row)));
        return;
      }
      if (type === "remove" || type === "trash") {
        downloads.update((list) => list.filter((row) => row.id !== id));
        void import("./lib/stores/ui").then((ui) => ui.pruneSelection(new Set(get(downloads).map((x) => x.id))));
        showToast({ kind: "info", title: type === "trash" ? "Moved to Trash" : "Removed from list" });
        return;
      }
      if (type === "copy-link" && d) {
        try {
          await navigator.clipboard?.writeText(d.url);
          showToast({ kind: "success", title: "Link copied", message: truncate(d.url, 56) });
        } catch {
          showToast({ kind: "error", title: "Couldn't copy link" });
        }
        return;
      }
      if (type === "auth" && d) {
        authTarget.set({ id, download: d });
        return;
      }
      if (type === "copy-path" || type === "open-folder" || type === "open-file") {
        showToast({ kind: "info", title: "Preview mode", message: "Filesystem actions need the desktop app." });
        return;
      }
      return;
    }

    try {
      if (type === "pause") await pauseDownload(id);
      else if (type === "resume") await resumeDownload(id);
      else if (type === "cancel") await cancelDownload(id);
      else if (type === "remove") await removeDownload(id);
      else if (type === "set-limit") await setDownloadSpeedLimit(id, limit ?? null);
      else if (type === "set-priority") await setDownloadPriority(id, priority ?? 1);
      else if (type === "copy-link" && d) {
        await api.copyText(d.url);
        showToast({ kind: "success", title: "Link copied", message: truncate(d.url, 56) });
      } else if (type === "copy-path" || type === "open-folder" || type === "open-file") {
        if (!d?.savePath) {
          showToast({ kind: "error", title: "No save path", message: "This download has no path yet." });
          return;
        }
        if (type === "copy-path") {
          await api.copyText(d.savePath);
          showToast({ kind: "success", title: "Path copied", message: truncate(d.savePath, 56) });
        } else if (type === "open-folder") {
          await api.openFolder(d.savePath, false);
        } else {
          await api.openFile(d.savePath);
        }
      } else if (type === "trash") {
        await api.trashDownload(id);
        await refreshDownloads();
        showToast({ kind: "info", title: "Moved to Trash" });
      } else if (type === "auth" && d) {
        authTarget.set({ id, download: d });
      }
    } catch (err) {
      showToast({ kind: "error", title: "Action failed", message: String(err) });
    }
  }

  // ── Bulk actions ────────────────────────────────────────────
  type BulkAction = { type: string; ids: string[]; limit?: number | null };

  function bulkTitle(type: string, count: number): string {
    switch (type) {
      case "pause":
        return `Paused ${count} ${downloadWord(count)}`;
      case "resume":
        return `Resumed ${count} ${downloadWord(count)}`;
      case "remove":
        return `Removed ${count} ${downloadWord(count)}`;
      case "trash":
        return `Moved ${count} ${downloadWord(count)} to Trash`;
      case "set-limit":
        return `Speed limit updated for ${count} ${downloadWord(count)}`;
      default:
        return `${count} ${downloadWord(count)} updated`;
    }
  }

  async function performBulk(type: string, ids: string[], limit: number | null = null): Promise<void> {
    if (ids.length === 0) return;
    if ($demoMode) {
      if (type === "merge") {
        showToast({ kind: "info", title: "Preview mode", message: "Merging needs the desktop engine and ffmpeg." });
        return;
      }
      const idSet = new Set(ids);
      if (type === "remove" || type === "trash") {
        downloads.update((list) => list.filter((d) => !idSet.has(d.id)));
        showToast({ kind: "info", title: bulkTitle(type, ids.length) });
        return;
      }
      downloads.update((list) =>
        list.map((d) => {
          if (!idSet.has(d.id)) return d;
          if (type === "pause") return { ...d, status: "paused" as const };
          if (type === "resume") return { ...d, status: "downloading" as const };
          if (type === "set-limit") return { ...d, speedLimit: limit };
          return d;
        }),
      );
      showToast({ kind: "info", title: bulkTitle(type, ids.length) });
      return;
    }

    try {
      if (type === "pause") await bulkPause(ids);
      else if (type === "resume") await bulkResume(ids);
      else if (type === "remove") await bulkRemove(ids);
      else if (type === "trash") await bulkTrash(ids);
      else if (type === "set-limit") await bulkSetLimit(ids, limit);
      showToast({ kind: "info", title: bulkTitle(type, ids.length) });
    } catch (err) {
      showToast({ kind: "error", title: "Bulk action failed", message: String(err) });
    }
  }

  async function onBulkAction(e: CustomEvent<BulkAction>) {
    const { type, ids, limit } = e.detail;
    if (!ids.length) return;
    if (type === "merge") {
      await mergeSelectedPair(ids);
      return;
    }
    await performBulk(type, ids, limit ?? null);
    if (type === "remove" || type === "trash") clearSelection();
  }

  async function mergeSelectedPair(ids: string[]) {
    if (ids.length !== 2) return;
    if ($demoMode) {
      showToast({ kind: "info", title: "Preview mode", message: "Merging needs the desktop engine and ffmpeg." });
      return;
    }
    showToast({
      kind: "info",
      title: "Merging…",
      message: "Copying the two streams into one file (no re-encode).",
      duration: 2500,
    });
    try {
      const res = await api.mergeDownloads(ids[0], ids[1]);
      const name = res.outputPath.split("/").pop() ?? res.outputPath;
      const size = fmtBytes(res.bytes);
      const streams =
        res.videoStreams != null && res.audioStreams != null
          ? `, ${res.videoStreams} video + ${res.audioStreams} audio streams`
          : ", unverified (ffprobe not installed)";
      showToast({
        kind: "success",
        title: "Merged into one file",
        message: `${name} (${size}${streams})`,
        duration: 8000,
      });
      api.notify("Video + audio merged", `${name} is ready`).catch(() => {});
      await refreshDownloads();
    } catch (err) {
      const msg = String(err);
      showToast({
        kind: "error",
        title: "Merge failed",
        message: /ffmpeg is not installed/i.test(msg)
          ? msg + " — install ffmpeg (e.g. `sudo apt install ffmpeg`) and retry."
          : msg,
        duration: 10000,
      });
    }
  }

  async function pauseAll() {
    const ids = $downloads
      .filter((d) => d.status === "downloading" || d.status === "connecting")
      .map((d) => d.id);
    if (ids.length === 0) {
      showToast({ kind: "info", title: "Nothing is downloading" });
      return;
    }
    await performBulk("pause", ids);
  }

  async function resumeAll() {
    const ids = $downloads
      .filter((d) => d.status === "paused" || d.status === "error")
      .map((d) => d.id);
    if (ids.length === 0) {
      showToast({ kind: "info", title: "Nothing to resume" });
      return;
    }
    await performBulk("resume", ids);
  }

  async function removeCompleted() {
    const ids = $downloads.filter((d) => d.status === "completed").map((d) => d.id);
    if (ids.length === 0) {
      showToast({ kind: "info", title: "No completed downloads" });
      return;
    }
    await performBulk("remove", ids);
  }

  // ── Command palette ─────────────────────────────────────────
  async function onPaletteAction(e: CustomEvent<{ type: string; mode?: string }>) {
    const { type, mode } = e.detail;
    if (type === "add") focusComposer();
    else if (type === "settings") {
      showCommandPalette.set(false);
      openSettings("general");
    } else if (type === "pause-all") await pauseAll();
    else if (type === "resume-all") await resumeAll();
    else if (type === "clear-completed") await removeCompleted();
    else if (type === "set-proxy" && mode) await applyPaletteProxy(mode);
  }

  async function applyPaletteProxy(mode: string) {
    if (mode === "manual") {
      openSettings("network", "proxy-url");
      return;
    }
    if (mode !== "none" && mode !== "system") return;
    try {
      await setProxyMode(mode, $settings?.proxy ?? null);
    } catch {
      // setProxyMode reports the failure itself.
    }
  }

  function onPaletteSelect(e: CustomEvent<{ id: string }>) {
    const d = $downloads.find((x) => x.id === e.detail.id);
    if (!d) return;
    activeFilter.set("all");
    searchQuery.set(d.filename || d.url);
  }

  // ── Clipboard / drag & drop ─────────────────────────────────
  async function checkClipboard() {
    if (get(demoMode) || !get(settings)?.clipboardMonitor) return;
    try {
      const text = await readText();
      if (text && splitUrls(text).length > 0) clipboardUrl.set(text.trim());
    } catch {
      // clipboard unavailable
    }
  }

  function startClipboardMonitor() {
    stopClipboardMonitor();
    clipTimer = setInterval(checkClipboard, 2000);
  }

  function stopClipboardMonitor() {
    if (clipTimer) clearInterval(clipTimer);
    clipTimer = null;
  }

  function onDragEnter(e: DragEvent) {
    e.preventDefault();
    dragDepth++;
    dragActive.set(true);
  }

  function onDragLeave(e: DragEvent) {
    e.preventDefault();
    dragDepth--;
    if (dragDepth <= 0) {
      dragDepth = 0;
      dragActive.set(false);
    }
  }

  function onDragOver(e: DragEvent) {
    e.preventDefault();
  }

  /**
   * Import local files dropped from another app. The same drop can
   * arrive through both Tauri's native drop event and the webview's
   * HTML5 drop; the second copy of an identical drop within 1.5 s is
   * ignored so a file is not imported twice.
   */
  async function importLocalSources(sources: string[]) {
    const unique = new Map<string, string>();
    for (const source of sources) {
      const key = localSourceKey(source);
      if (key && !unique.has(key)) unique.set(key, source);
    }
    if (unique.size === 0) return;
    const key = [...unique.keys()].sort().join("\n");
    const now = Date.now();
    if (key === lastLocalImport.key && now - lastLocalImport.at < 1500) return;
    lastLocalImport = { key, at: now };
    if (get(demoMode)) {
      showToast({
        kind: "info",
        title: "Preview mode",
        message: "Importing local files needs the desktop app.",
      });
      return;
    }
    try {
      const result = await addLocalFilesFromPaths([...unique.values()]);
      if (result.added.length > 0) {
        showToast({
          kind: "success",
          title:
            result.added.length === 1
              ? "File imported"
              : `${result.added.length} files imported`,
          message: result.added[0]?.filename ?? "",
        });
      }
      if (result.errors.length > 0) {
        showToast({
          kind: "error",
          title:
            result.added.length > 0
              ? `${result.errors.length} couldn't be imported`
              : "Couldn't import file",
          message: result.errors[0],
        });
      }
    } catch (err) {
      showToast({ kind: "error", title: "Couldn't import file", message: String(err) });
    }
  }

  async function onDrop(e: DragEvent) {
    e.preventDefault();
    dragDepth = 0;
    dragActive.set(false);
    const raw = e.dataTransfer?.getData("text/uri-list") || e.dataTransfer?.getData("text/plain") || "";
    // Local files: a `file://` URL in the uri-list, an absolute path in
    // plain text, or a File entry that carries its path (Tauri/webview).
    const filePaths = Array.from(e.dataTransfer?.files ?? [])
      .map((file) => (file as File & { path?: string }).path)
      .filter((path): path is string => typeof path === "string" && path.length > 0);
    const localSources = localPathsFromDrop(raw, filePaths);
    if (localSources.length > 0) void importLocalSources(localSources);
    // One parser for paste, clipboard and drop: whitespace separated,
    // non-URL tokens (`#` comments in a uri-list) ignored, duplicates
    // removed.
    const urls = splitUrls(raw);
    if (urls.length === 0 && localSources.length === 0) {
      showToast({ kind: "info", title: "No links found", message: "Drop http(s) links to add them." });
      return;
    }
    if (urls.length === 0) return;
    let added = 0;
    let first = "";
    for (const url of urls) {
      try {
        await addDownloadFromUrl({ url });
        added++;
        if (!first) first = filenameFromUrl(url);
      } catch (err) {
        showToast({ kind: "error", title: "Couldn't add download", message: String(err) });
      }
    }
    if (added > 0) {
      showToast({
        kind: "success",
        title: `${added} ${downloadWord(added)} added`,
        message: first,
      });
    }
  }

  // ── Keyboard shortcuts ──────────────────────────────────────
  function isEditable(target: EventTarget | null): boolean {
    const el = target as HTMLElement | null;
    if (!el) return false;
    return ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) || el.isContentEditable;
  }

  function onGlobalKeydown(e: KeyboardEvent) {
    const mod = isMac ? e.metaKey : e.ctrlKey;
    const key = e.key.toLowerCase();
    const editing = isEditable(e.target);
    const rawModal = $captureQueue.length > 0 || $authTarget !== null;

    // Reorder the focused row with Alt+↑/↓ — the keyboard alternative
    // to dragging, available wherever focus sits inside a row (except
    // text fields, where Alt+arrow belongs to the caret).
    if (e.altKey && (key === "arrowup" || key === "arrowdown") && !editing && !anyModalOpen) {
      const row = (e.target as HTMLElement | null)?.closest<HTMLElement>("[data-download-id]");
      const id = row?.dataset.downloadId;
      if (id) {
        const from = visible.findIndex((d) => d.id === id);
        const to = key === "arrowup" ? from - 1 : from + 1;
        if (from >= 0 && to >= 0 && to < visible.length) {
          e.preventDefault();
          e.stopPropagation();
          void moveRow(from, to);
        }
        return;
      }
    }

    if (mod && key === "k") {
      if ($showSettings || rawModal) return;
      e.preventDefault();
      showCommandPalette.update((v) => !v);
      return;
    }
    if (mod && key === ",") {
      if (rawModal) return;
      e.preventDefault();
      showCommandPalette.set(false);
      if ($showSettings) closeSettings();
      else openSettings("general");
      return;
    }
    if (mod && key === "n") {
      if (anyModalOpen) return;
      e.preventDefault();
      focusComposer();
      return;
    }
    if (key === "/" && !mod && !editing && !anyModalOpen) {
      e.preventDefault();
      topbar?.focusSearch();
      return;
    }
    if (mod && key === "a" && !editing && !anyModalOpen) {
      e.preventDefault();
      selectAll(visibleIds);
      return;
    }
    if (e.key === "Escape") {
      if ($showSettings) {
        closeSettings();
        return;
      }
      if ($showCommandPalette) {
        showCommandPalette.set(false);
        return;
      }
      if (rawModal) return;
      if ($hasSelection) clearSelection();
    }
  }

  // ── Scroll lock (idempotent, not reference-counted) ─────────
  let prevBodyOverflow = "";
  let prevHtmlOverflow = "";
  let scrollLocked = false;

  function setBodyScrollLocked(locked: boolean) {
    if (typeof document === "undefined" || locked === scrollLocked) return;
    scrollLocked = locked;
    const body = document.body;
    const html = document.documentElement;
    if (locked) {
      prevBodyOverflow = body.style.overflow;
      prevHtmlOverflow = html.style.overflow;
      body.style.setProperty("overflow", "hidden", "important");
      html.style.setProperty("overflow", "hidden", "important");
    } else {
      body.style.removeProperty("overflow");
      html.style.removeProperty("overflow");
      if (prevBodyOverflow) body.style.overflow = prevBodyOverflow;
      if (prevHtmlOverflow) html.style.overflow = prevHtmlOverflow;
    }
  }

  $: if (typeof window !== "undefined") {
    setBodyScrollLocked(anyModalOpen);
  }

  onMount(() => {
    isMac = /Mac|iPhone|iPad/i.test(navigator.platform);
    stopGlassLight = startGlassLight();

    (async () => {
      try {
        await api.listDownloads();
        await refreshDownloads();
      } catch {
        demoMode.set(true);
        downloads.set(seedDemo());
        stopDemoSim = startDemoSimulation();
      }
      await loadSettings();
      await checkClipboard();
      startClipboardMonitor();
      startSpeedMonitor();
      await startEventListener();
      if (!get(demoMode)) {
        try {
          // Tauri's native drop event carries local file paths (the
          // webview HTML5 drop does not always expose them, and on
          // Windows it is disabled while native drag-drop is on).
          unlistenDragDrop = await getCurrentWebview().onDragDropEvent((event) => {
            const payload = event.payload;
            if (payload.type === "enter") {
              dragActive.set(true);
            } else if (payload.type === "leave") {
              dragActive.set(false);
            } else if (payload.type === "drop") {
              dragActive.set(false);
              dragDepth = 0;
              void importLocalSources(payload.paths);
            }
          });
        } catch {
          // Browser preview / no Tauri webview: HTML5 drop still works.
        }
      }
      api
        .probeFfmpeg()
        .then((tool) => (ffmpegState = tool))
        .catch(() => (ffmpegState = null));
    })();
  });

  onDestroy(() => {
    stopGlassLight?.();
    stopGlassLight = null;
    stopClipboardMonitor();
    stopSpeedMonitor();
    stopEventListener();
    unlistenDragDrop?.();
    unlistenDragDrop = null;
    stopDemoSim?.();
    setBodyScrollLocked(false);
  });
</script>

<svelte:window
  on:keydown={onGlobalKeydown}
  on:dragenter={onDragEnter}
  on:dragleave={onDragLeave}
  on:dragover={onDragOver}
  on:drop={onDrop}
/>

<div
  class="app"
  class:has-selection={$hasSelection}
>
  <div class="ambient" aria-hidden="true">
    <span class="orb orb-one"></span>
    <span class="orb orb-two"></span>
    <span class="orb orb-three"></span>
    <span class="orb orb-four"></span>
    <span class="orb orb-five"></span>
    <span class="vignette"></span>
  </div>

  <div class="shell" use:inert={anyModalOpen}>
    <Sidebar />

    <main class="workspace">
      <TopBar
        bind:this={topbar}
        title={viewTitle}
        subtitle={viewSubtitle}
        searchPlaceholder={isHistory ? "Search history" : "Search downloads"}
        on:add={focusComposer}
      />

      <div class="workspace-scroll">
        <div class="top-grid">
          <AddComposer bind:this={composer} />
          <ActivityCard />
        </div>

        {#if isHistory}
          <HistoryView
            entries={historyVisible}
            total={$historyEntries.length}
            loading={$historyLoading}
            error={$historyError}
            query={query}
            on:redownload={onHistoryRedownload}
            on:refresh={() => void loadHistory()}
            on:clearsearch={clearSearch}
          />
        {:else}
        <section class="queue" aria-labelledby="queue-title">
          <header class="queue-head">
            <div class="queue-title">
              <h2 id="queue-title">Queue</h2>
              <span class="queue-count numeric">{visible.length}</span>
            </div>
            {#if visible.length > 1}
              <span class="queue-hint">Reorder with <kbd>Alt</kbd><kbd>↑</kbd><kbd>↓</kbd></span>
            {/if}
          </header>

          {#if visible.length === 0}
            <EmptyState
              icon={emptyIcon}
              title={emptyTitle}
              message={emptyMessage}
              hints={emptyHints}
              primaryLabel={emptyPrimaryLabel}
              primaryIcon={emptyPrimaryIcon}
              onPrimary={emptyPrimary}
              secondaryLabel={emptySecondaryLabel}
              onSecondary={emptySecondary}
            />
          {:else}
            <div class="queue-list" role="list" aria-label="Download queue">
              {#each visible as d, i (d.id)}
                <div
                  class="row-wrap"
                  role="listitem"
                  data-download-id={d.id}
                  aria-setsize={visible.length}
                  aria-posinset={i + 1}
                  animate:flip={{ duration: 220 }}
                >
                  <DownloadCard
                    download={d}
                    selected={$selectedIds.has(d.id)}
                    on:action={onAction}
                    on:select={onRowSelect}
                  />
                </div>
              {/each}
            </div>
          {/if}
        </section>
        {/if}
      </div>
    </main>
  </div>

  <SelectionBar {ffmpegState} on:action={onBulkAction} />

  <SettingsSheet />
  <CommandPalette on:action={onPaletteAction} on:select-download={onPaletteSelect} />
  <CaptureSheet />
  <AuthSheet />
  <ToastStack />
  <div class="sr-only" role="status" aria-live="polite" aria-atomic="true">{rowAnnouncement}</div>

  {#if $dragActive}
    <div class="dropveil" transition:fade={{ duration: 160 }}>
      <div class="drop-box glass-strong">
        <span class="drop-icon"><Icon name="upload" size={30} stroke={1.6} /></span>
        <div class="drop-title">Drop to download</div>
        <div class="drop-sub">Release the link anywhere. DM adds it to the queue.</div>
      </div>
    </div>
  {/if}
</div>

<style>
  .app {
    position: relative;
    height: 100%;
    padding: var(--shell-pad);
    overflow: hidden;
    isolation: isolate;
  }

  .ambient {
    position: absolute;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    background:
      radial-gradient(120% 90% at 50% -12%, rgba(255, 255, 255, 0.06), transparent 58%),
      var(--bg-base);
  }

  /* A fine film grain makes the lens read as a physical material. */
  .ambient::after {
    content: "";
    position: absolute;
    inset: -40%;
    z-index: 2;
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='180' height='180'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.85' numOctaves='2' stitchTiles='stitch'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E");
    background-size: 180px 180px;
    opacity: var(--noise-opacity);
    filter: var(--noise-filter);
    mix-blend-mode: soft-light;
    pointer-events: none;
  }

  .orb {
    position: absolute;
    border-radius: 50%;
    pointer-events: none;
    transform: translateZ(0);
    will-change: transform;
    animation: orb-drift 44s var(--ease-liquid) infinite;
  }

  @keyframes orb-drift {
    0% {
      transform: translate3d(0, 0, 0) scale(1);
    }
    33% {
      transform: translate3d(2.4vw, 1.8vh, 0) scale(1.06);
    }
    66% {
      transform: translate3d(-1.6vw, 2.6vh, 0) scale(0.96);
    }
    100% {
      transform: translate3d(0, 0, 0) scale(1);
    }
  }

  .orb-one {
    width: 66vw;
    height: 66vw;
    left: -20vw;
    top: -32vw;
    background: radial-gradient(circle at 45% 45%, var(--ambient-1) 0%, transparent 64%);
  }

  .orb-two {
    width: 48vw;
    height: 48vw;
    right: -12vw;
    top: -16vw;
    background: radial-gradient(circle at 50% 50%, var(--ambient-2) 0%, transparent 62%);
  }

  .orb-three {
    width: 58vw;
    height: 58vw;
    right: 6vw;
    bottom: -34vw;
    background: radial-gradient(circle at 50% 50%, var(--ambient-3) 0%, transparent 64%);
  }

  .orb-four {
    width: 40vw;
    height: 40vw;
    left: 8vw;
    bottom: -25vw;
    background: radial-gradient(circle at 50% 50%, var(--ambient-4) 0%, transparent 62%);
  }

  .orb-five {
    width: 30vw;
    height: 30vw;
    left: 44vw;
    top: 18vh;
    background: radial-gradient(circle at 50% 50%, var(--ambient-5) 0%, transparent 64%);
  }

  .orb-one {
    animation-duration: 52s;
    animation-delay: -6s;
  }

  .orb-two {
    animation-duration: 46s;
    animation-delay: -18s;
    animation-direction: reverse;
  }

  .orb-three {
    animation-duration: 58s;
    animation-delay: -28s;
  }

  .orb-four {
    animation-duration: 48s;
    animation-delay: -12s;
    animation-direction: reverse;
  }

  .orb-five {
    animation-duration: 42s;
    animation-delay: -22s;
  }

  :global([data-theme="light"]) .orb {
    mix-blend-mode: multiply;
    opacity: 0.72;
  }

  .vignette {
    position: absolute;
    inset: 0;
    background:
      radial-gradient(120% 90% at 50% 0%, transparent 40%, rgba(0, 0, 0, 0.22) 100%),
      linear-gradient(180deg, transparent 60%, rgba(0, 0, 0, 0.14) 100%);
    pointer-events: none;
  }

  :global([data-theme="light"]) .vignette {
    background:
      radial-gradient(120% 90% at 50% 0%, transparent 45%, rgba(30, 62, 122, 0.12) 100%),
      linear-gradient(180deg, transparent 65%, rgba(30, 62, 122, 0.06) 100%);
  }

  .shell {
    position: relative;
    z-index: 1;
    display: grid;
    grid-template-columns: var(--sidebar-width) minmax(0, 1fr);
    gap: var(--shell-gap);
    height: 100%;
    min-height: 0;
  }

  .workspace {
    display: flex;
    flex-direction: column;
    gap: var(--shell-gap);
    min-width: 0;
    min-height: 0;
  }

  .workspace-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 4px 8px 24px 2px;
    scrollbar-gutter: stable;
  }

  .app.has-selection .workspace-scroll {
    padding-bottom: 96px;
  }

  .top-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.65fr) minmax(250px, 0.85fr);
    gap: var(--shell-gap);
    align-items: stretch;
    margin-bottom: 18px;
  }

  .queue {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .queue-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 2px 2px 2px 4px;
  }

  .queue-title {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .queue-title h2 {
    font-size: var(--text-2xl);
    letter-spacing: -0.022em;
  }

  .queue-count {
    color: var(--text-tertiary);
    font-size: var(--text-sm);
    font-weight: 500;
  }

  .queue-hint {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-tertiary);
    font-size: var(--text-xs);
  }

  .queue-hint kbd {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 20px;
    height: 20px;
    padding: 0 5px;
    border: 1px solid var(--control-border);
    border-radius: 6px;
    background: var(--control-bg);
    color: var(--text-secondary);
    font-family: var(--font-ui);
    font-size: var(--text-2xs);
    font-weight: 600;
  }

  .queue-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .row-wrap {
    display: block;
  }

  .dropveil {
    position: fixed;
    inset: 0;
    z-index: var(--z-drag);
    display: grid;
    place-items: center;
    background: var(--drop-veil);
    -webkit-backdrop-filter: blur(20px) saturate(130%);
    backdrop-filter: blur(20px) saturate(130%);
    pointer-events: none;
  }

  .drop-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    width: min(440px, calc(100vw - 40px));
    padding: 34px 32px 32px;
    border-radius: 28px;
    text-align: center;
  }

  .drop-icon {
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    margin-bottom: 15px;
    border-radius: 20px;
    background: var(--accent-soft);
    color: var(--accent);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.3),
      0 18px 40px -24px var(--accent-glow);
  }

  .drop-title {
    font-family: var(--font-display);
    font-size: var(--text-3xl);
    font-weight: 600;
    letter-spacing: -0.025em;
  }

  .drop-sub {
    margin-top: 6px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    line-height: 1.5;
  }

  @media (max-width: 1040px) {
    .shell {
      grid-template-columns: 78px minmax(0, 1fr);
    }
  }

  @media (max-width: 960px) {
    .top-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 760px) {
    :global(:root) {
      --shell-pad: 10px;
      --shell-gap: 10px;
    }

    .workspace-scroll {
      padding-right: 4px;
    }

    .queue-hint {
      display: none;
    }
  }
</style>
