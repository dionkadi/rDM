import { describe, expect, it } from "vitest";
import type { HistoryEntry } from "../types";
import { filterHistory } from "./history";

const entries: HistoryEntry[] = [
  {
    id: 2,
    downloadId: null,
    url: "https://cdn.test/Design.zip",
    filename: "Design.zip",
    size: 10,
    finishedAt: null,
    category: null,
    checksumOk: null,
  },
  {
    id: 1,
    downloadId: null,
    url: "https://cdn.test/movie.mp4",
    filename: "movie.mp4",
    size: 20,
    finishedAt: null,
    category: "video",
    checksumOk: true,
  },
];

describe("filterHistory", () => {
  it("matches filename and URL case-insensitively", () => {
    expect(filterHistory(entries, "design").map((e) => e.id)).toEqual([2]);
    expect(filterHistory(entries, "MOVIE").map((e) => e.id)).toEqual([1]);
    expect(filterHistory(entries, "cdn.test/").map((e) => e.id)).toEqual([2, 1]);
  });

  it("returns the original list for a blank query, empty for no match", () => {
    expect(filterHistory(entries, "   ")).toBe(entries);
    expect(filterHistory(entries, "nothing-here")).toEqual([]);
  });
});
