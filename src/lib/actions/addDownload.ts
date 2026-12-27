import { get } from "svelte/store";
import type { Download } from "../types";
import { addDownload, downloads } from "../stores/downloads";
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
