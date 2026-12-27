// Completion archive ("History" view). Hydrated from the engine's
// append-only `history` table; preview mode shows seeded entries.
import { get, writable } from "svelte/store";
import * as api from "../api";
import type { HistoryEntry } from "../types";
import { seedHistory } from "../demo";
import { demoMode } from "./ui";

export const historyEntries = writable<HistoryEntry[]>([]);
export const historyLoading = writable(false);
export const historyError = writable<string | null>(null);

/** Read the newest page of history. Safe to call whenever the History
 *  view is shown or a download completes while it is open. */
export async function loadHistory(): Promise<void> {
  historyLoading.set(true);
  historyError.set(null);
  try {
    historyEntries.set(get(demoMode) ? seedHistory() : await api.listHistory());
  } catch (e) {
    historyError.set(String(e));
  } finally {
    historyLoading.set(false);
  }
}
