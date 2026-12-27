import { describe, expect, it } from "vitest";
import {
  isUrl,
  isLocalPathSource,
  localPathsFromDrop,
  localSourceKey,
  splitUrls,
} from "./formatters";

describe("URL/token helpers", () => {
  it("splitUrls splits on spaces, tabs and newlines", () => {
    expect(
      splitUrls("https://a.test/1 https://a.test/2\nhttps://a.test/3\thttps://a.test/4"),
    ).toEqual(["https://a.test/1", "https://a.test/2", "https://a.test/3", "https://a.test/4"]);
  });

  it("splitUrls removes duplicates, keeping the first position", () => {
    expect(splitUrls("https://a.test/2 https://a.test/1 https://a.test/2")).toEqual([
      "https://a.test/2",
      "https://a.test/1",
    ]);
  });

  it("splitUrls ignores non-URL tokens and uri-list comments", () => {
    expect(
      splitUrls("# comment\nhttps://a.test/1 some title\nftp://a.test/x\nhttps://a.test/2"),
    ).toEqual(["https://a.test/1", "https://a.test/2"]);
    expect(splitUrls("   \n\t ")).toEqual([]);
  });

  it("isUrl only accepts complete http(s) URLs", () => {
    expect(isUrl("https://a.test/file.zip")).toBe(true);
    expect(isUrl("  http://a.test/x  ")).toBe(true);
    expect(isUrl("a.test/file.zip")).toBe(false);
    expect(isUrl("file:///tmp/a.zip")).toBe(false);
    expect(isUrl("https://a.test/a b")).toBe(false);
  });

  it("isLocalPathSource accepts file URLs and absolute paths only", () => {
    expect(isLocalPathSource("file:///home/user/a.zip")).toBe(true);
    expect(isLocalPathSource("FILE:///home/user/a.zip")).toBe(true);
    expect(isLocalPathSource("/home/user/a.zip")).toBe(true);
    expect(isLocalPathSource("C:\\Users\\me\\a.zip")).toBe(true);
    expect(isLocalPathSource("relative/a.zip")).toBe(false);
    expect(isLocalPathSource("https://example.com/a.zip")).toBe(false);
    expect(isLocalPathSource("")).toBe(false);
  });

  it("localSourceKey decodes file URLs and Windows drive paths", () => {
    expect(localSourceKey("file:///home/user/My%20File.zip")).toBe("/home/user/My File.zip");
    expect(localSourceKey("file:///C:/Users/me/a.zip")).toBe("C:/Users/me/a.zip");
    expect(localSourceKey("/home/user/a.zip")).toBe("/home/user/a.zip");
  });

  it("localPathsFromDrop keeps file URLs, absolute paths and File paths, deduped", () => {
    const text = "file:///home/user/a%20b.zip\n/home/user/c.zip https://example.com/x.zip";
    // The File entry's `/home/user/a b.zip` and the uri-list's encoded
    // file URL are the same path, so only the first is kept.
    expect(localPathsFromDrop(text, ["/home/user/a b.zip", "relative/x"])).toEqual([
      "/home/user/a b.zip",
      "/home/user/c.zip",
    ]);
  });
});
