import test from "node:test";
import assert from "node:assert/strict";
import { isUrl, splitUrls } from "../src/lib/utils/formatters.ts";

test("splitUrls splits on spaces, tabs and newlines", () => {
  assert.deepEqual(
    splitUrls("https://a.test/1 https://a.test/2\nhttps://a.test/3\thttps://a.test/4"),
    ["https://a.test/1", "https://a.test/2", "https://a.test/3", "https://a.test/4"],
  );
});

test("splitUrls removes duplicates, keeping the first position", () => {
  assert.deepEqual(
    splitUrls("https://a.test/2 https://a.test/1 https://a.test/2"),
    ["https://a.test/2", "https://a.test/1"],
  );
});

test("splitUrls ignores non-URL tokens and uri-list comments", () => {
  assert.deepEqual(
    splitUrls("# comment\nhttps://a.test/1 some title\nftp://a.test/x\nhttps://a.test/2"),
    ["https://a.test/1", "https://a.test/2"],
  );
  assert.deepEqual(splitUrls("   \n\t "), []);
});

test("isUrl only accepts complete http(s) URLs", () => {
  assert.equal(isUrl("https://a.test/file.zip"), true);
  assert.equal(isUrl("  http://a.test/x  "), true);
  assert.equal(isUrl("a.test/file.zip"), false);
  assert.equal(isUrl("file:///tmp/a.zip"), false);
  assert.equal(isUrl("https://a.test/a b"), false);
});
