// Shared visibility store for the per-download AuthSheet.
//
// The sheet is a singleton rendered at the App level. A DownloadCard action
// sets the store to the selected row; the sheet listens to it and closes by
// setting it back to null. Auth data is applied through the Tauri command
// surface and stays in memory for the session.
import { writable } from "svelte/store";
import type { Download } from "../types";

/** The sheet's target — null when closed. */
export type AuthSheetTarget = { id: string; download: Download } | null;

export const authTarget = writable<AuthSheetTarget>(null);
