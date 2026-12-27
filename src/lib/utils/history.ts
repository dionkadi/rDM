import type { HistoryEntry } from "../types";

/** Filter the archive by filename or URL (the global search box). */
export function filterHistory(entries: HistoryEntry[], query: string): HistoryEntry[] {
  const q = query.trim().toLowerCase();
  if (!q) return entries;
  return entries.filter(
    (entry) =>
      entry.filename.toLowerCase().includes(q) || entry.url.toLowerCase().includes(q),
  );
}
