import { get } from "svelte/store";
import type { Download } from "../types";
import * as api from "../api";
import { addDownload, downloads, refreshDownloads } from "../stores/downloads";
import { demoMode } from "../stores/ui";
import { isUrl } from "../utils/formatters";
import { makeDemoDownload } from "../demo";

export interface AddDownloadInput {
  url: string;
  category?: string | null;
  filename?: string | null;
  speedLimit?: number | null;
  checksum?: { algorithm: string; expected: string } | null;
}

/** Queue one URL. Throws a human-readable error when validation or the
 *  engine rejects it; the caller keeps the URL in the field. */
export async function addDownloadFromUrl(input: AddDownloadInput): Promise<Download | null> {
  const url = input.url.trim();
  if (!isUrl(url)) throw new Error("Enter a complete http(s) URL.");

  if (get(demoMode)) {
    const row = makeDemoDownload(
      url,
      input.category ?? null,
      input.speedLimit ?? null,
      input.filename ?? null,
      input.checksum ?? null,
    );
    downloads.update((list) => [row, ...list]);
    return row;
  }

  await addDownload({
    url,
    category: input.category ?? null,
    filename: input.filename ?? null,
    speedLimit: input.speedLimit ?? null,
    checksum: input.checksum ?? null,
  });
  return null;
}

/**
 * Import local files dropped from another application. The engine
 * copies each file into the download folder (`file://` source), so the
 * rows behave like normal completed downloads. Returns the queued rows
 * and the per-entry errors the command reported.
 */
export async function addLocalFilesFromPaths(
  paths: string[],
): Promise<{ added: Download[]; errors: string[] }> {
  if (get(demoMode)) {
    throw new Error("Importing local files needs the desktop app.");
  }
  const result = await api.addLocalFiles(paths);
  await refreshDownloads();
  return result;
}
