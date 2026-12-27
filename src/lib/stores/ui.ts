// UI state — theme, navigation, selection, overlays and transient feedback.
// Backend data lives in downloads.ts / settings.ts.
import { writable, derived } from "svelte/store";
import { browser } from "../utils/env";

// ── Theme ────────────────────────────────────────────────────
export type ThemeKey = "dark" | "light" | "system";
const THEME_KEY = "dm-theme";
const mediaQuery =
  typeof window === "undefined"
    ? null
    : window.matchMedia("(prefers-color-scheme: light)");

function readStoredTheme(): ThemeKey {
  if (typeof localStorage === "undefined") return "system";
  const v = localStorage.getItem(THEME_KEY);
  return v === "light" || v === "dark" || v === "system" ? v : "system";
}

function effectiveTheme(stored: ThemeKey): "dark" | "light" {
  if (stored === "system") return mediaQuery?.matches ? "light" : "dark";
  return stored;
}

export const effectiveThemeStore = writable<"dark" | "light">(
  effectiveTheme(readStoredTheme()),
);

function applyTheme(theme: "dark" | "light"): void {
  if (typeof document !== "undefined") {
    document.documentElement.setAttribute("data-theme", theme);
    const meta = document.querySelector<HTMLMetaElement>(
      'meta[name="color-scheme"]',
    );
    if (meta) meta.content = theme;
  }
  effectiveThemeStore.set(theme);
}

export const theme = writable<ThemeKey>(readStoredTheme());

if (browser) {
  theme.subscribe((stored) => {
    if (typeof localStorage !== "undefined") localStorage.setItem(THEME_KEY, stored);
    applyTheme(effectiveTheme(stored));
  });
  if (mediaQuery && typeof mediaQuery.addEventListener === "function") {
    mediaQuery.addEventListener("change", () => {
      if (readStoredTheme() === "system") applyTheme(effectiveTheme("system"));
    });
  }
  applyTheme(effectiveTheme(readStoredTheme()));
}

export function setTheme(next: ThemeKey): void {
  theme.set(next);
}

// ── Navigation / filters ─────────────────────────────────────
export type FilterKey =
  | "all"
  | "active"
  | "queued"
  | "paused"
  | "completed"
  | "error"
  | "video"
  | "audio"
  | "archive"
  | "document"
  | "image"
  | "binary"
  | "history";

export const FILTER_LABELS: Record<FilterKey, string> = {
  all: "All downloads",
  active: "Active",
  queued: "Queued",
  paused: "Paused",
  completed: "Completed",
  error: "Failed",
  video: "Video",
  audio: "Audio",
  archive: "Archives",
  document: "Documents",
  image: "Images",
  binary: "Software",
  history: "History",
};

export const activeFilter = writable<FilterKey>("all");
export const searchQuery = writable("");

// ── Settings window ──────────────────────────────────────────
export type SettingsTab =
  | "general"
  | "appearance"
  | "network"
  | "schedule"
  | "categories"
  | "browser"
  | "about";

export const showSettings = writable(false);
export const settingsTab = writable<SettingsTab>("general");
export const settingsFocus = writable<"proxy-url" | null>(null);

export function openSettings(
  tab: SettingsTab = "general",
  focus: "proxy-url" | null = null,
): void {
  settingsTab.set(tab);
  settingsFocus.set(focus);
  showSettings.set(true);
}

export function closeSettings(): void {
  showSettings.set(false);
  settingsFocus.set(null);
}

// ── Command palette ──────────────────────────────────────────
export const showCommandPalette = writable(false);

// ── Toasts ───────────────────────────────────────────────────
export interface Toast {
  id: string;
  kind: "success" | "error" | "info" | "warning";
  title: string;
  message?: string;
  duration?: number;
  action?: { label: string; handler: () => void };
}

export const toasts = writable<Toast[]>([]);

let toastId = 0;
export function showToast(toast: Omit<Toast, "id">): string {
  const id = `toast-${++toastId}`;
  const t: Toast = { id, duration: 4200, ...toast };
  toasts.update((list) => [...list, t]);
  if (t.duration && t.duration > 0) {
    setTimeout(() => dismissToast(id), t.duration);
  }
  return id;
}

export function dismissToast(id: string): void {
  toasts.update((list) => list.filter((t) => t.id !== id));
}

// ── Clipboard / drag / demo ──────────────────────────────────
export const clipboardUrl = writable("");
export const dragActive = writable(false);
export const globalSpeedLimitLabel = writable<string>("Unlimited");
export const demoMode = writable(false);

// ── Browser bridge ───────────────────────────────────────────
export interface ExtensionStatus {
  kind: "ok" | "starting" | "offline" | "error";
  label: string;
  port: number;
  lastActivity: string;
  lastError: string | null;
}

export const extensionStatus = writable<ExtensionStatus>({
  kind: "starting",
  label: "Checking…",
  port: 9157,
  lastActivity: "—",
  lastError: null,
});

export function recordNativeHostEvent(): void {
  extensionStatus.update((s) => ({
    ...s,
    kind: "ok",
    label: "Ready",
    lastActivity: new Date().toLocaleTimeString(),
    lastError: null,
  }));
}

export function recordNativeHostError(msg: string): void {
  extensionStatus.update((s) => ({
    ...s,
    kind: "error",
    label: "Error",
    lastActivity: new Date().toLocaleTimeString(),
    lastError: msg,
  }));
}

// ── Selection ────────────────────────────────────────────────
export const selectedIds = writable<Set<string>>(new Set());
export const lastSelectedId = writable<string | null>(null);
export const hasSelection = derived(selectedIds, ($s) => $s.size > 0);

export function selectOne(id: string): void {
  selectedIds.update((s) => {
    if (s.has(id)) return s;
    const next = new Set(s);
    next.add(id);
    return next;
  });
  lastSelectedId.set(id);
}

export function deselectOne(id: string): void {
  selectedIds.update((s) => {
    if (!s.has(id)) return s;
    const next = new Set(s);
    next.delete(id);
    return next;
  });
  lastSelectedId.update((last) => (last === id ? null : last));
}

export function toggleSelect(id: string): boolean {
  let nowSelected = false;
  selectedIds.update((s) => {
    const next = new Set(s);
    if (next.has(id)) {
      next.delete(id);
      nowSelected = false;
    } else {
      next.add(id);
      nowSelected = true;
    }
    return next;
  });
  lastSelectedId.set(id);
  return nowSelected;
}

export function selectRange(
  orderedIds: readonly string[],
  lastId: string | null,
  currentId: string,
  adding: boolean,
): void {
  if (!orderedIds.includes(currentId)) return;
  if (!lastId || !orderedIds.includes(lastId) || lastId === currentId) {
    if (adding) selectOne(currentId);
    else deselectOne(currentId);
    return;
  }
  const a = orderedIds.indexOf(lastId);
  const b = orderedIds.indexOf(currentId);
  const [lo, hi] = a < b ? [a, b] : [b, a];
  const range = orderedIds.slice(lo, hi + 1);
  selectedIds.update((s) => {
    const next = new Set(s);
    for (const id of range) {
      if (adding) next.add(id);
      else next.delete(id);
    }
    return next;
  });
  lastSelectedId.set(currentId);
}

export function selectAll(orderedIds: readonly string[]): void {
  selectedIds.set(new Set(orderedIds));
  if (orderedIds.length > 0) lastSelectedId.set(orderedIds[orderedIds.length - 1]);
}

export function clearSelection(): void {
  selectedIds.set(new Set());
  lastSelectedId.set(null);
}

export function pruneSelection(remainingIds: ReadonlySet<string>): void {
  selectedIds.update((s) => {
    let changed = false;
    const next = new Set<string>();
    for (const id of s) {
      if (remainingIds.has(id)) next.add(id);
      else changed = true;
    }
    return changed ? next : s;
  });
}
