import test from "node:test";
import assert from "node:assert/strict";
import { filterHistory } from "../src/lib/utils/history.ts";

const entries = [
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

test("filterHistory matches filename and URL case-insensitively", () => {
  assert.deepEqual(filterHistory(entries, "design").map((e) => e.id), [2]);
  assert.deepEqual(filterHistory(entries, "MOVIE").map((e) => e.id), [1]);
  assert.deepEqual(filterHistory(entries, "cdn.test/").map((e) => e.id), [2, 1]);
});

test("filterHistory returns the original list for a blank query, empty for no match", () => {
  assert.equal(filterHistory(entries, "   "), entries);
  assert.deepEqual(filterHistory(entries, "nothing-here"), []);
});
