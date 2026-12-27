import test from "node:test";
import assert from "node:assert/strict";
import {
  isUrl,
  isLocalPathSource,
  localPathsFromDrop,
  localSourceKey,
  splitUrls,
} from "../src/lib/utils/formatters.ts";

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

test("isLocalPathSource accepts file URLs and absolute paths only", () => {
  assert.equal(isLocalPathSource("file:///home/user/a.zip"), true);
  assert.equal(isLocalPathSource("FILE:///home/user/a.zip"), true);
  assert.equal(isLocalPathSource("/home/user/a.zip"), true);
  assert.equal(isLocalPathSource("C:\\Users\\me\\a.zip"), true);
  assert.equal(isLocalPathSource("relative/a.zip"), false);
  assert.equal(isLocalPathSource("https://example.com/a.zip"), false);
  assert.equal(isLocalPathSource(""), false);
});

test("localSourceKey decodes file URLs and Windows drive paths", () => {
  assert.equal(localSourceKey("file:///home/user/My%20File.zip"), "/home/user/My File.zip");
  assert.equal(localSourceKey("file:///C:/Users/me/a.zip"), "C:/Users/me/a.zip");
  assert.equal(localSourceKey("/home/user/a.zip"), "/home/user/a.zip");
});

test("localPathsFromDrop keeps file URLs, absolute paths and File paths, deduped", () => {
  const text = "file:///home/user/a%20b.zip\n/home/user/c.zip https://example.com/x.zip";
  // The File entry's `/home/user/a b.zip` and the uri-list's encoded
  // file URL are the same path, so only the first is kept.
  assert.deepEqual(localPathsFromDrop(text, ["/home/user/a b.zip", "relative/x"]), [
    "/home/user/a b.zip",
    "/home/user/c.zip",
  ]);
});
