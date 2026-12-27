import { describe, expect, it } from "vitest";
import { fireEvent, render } from "@testing-library/svelte";
import DownloadCard from "./DownloadCard.svelte";
import type { Download } from "../types";

const download: Download = {
  id: "row-1",
  url: "https://cdn.test/file.bin",
  filename: "file.bin",
  savePath: "/downloads/file.bin",
  totalSize: 1000,
  downloaded: 400,
  status: "downloading",
  category: null,
  contentType: null,
  chunks: [],
  speedLimit: null,
  proxy: null,
  checksum: null,
  error: null,
  createdAt: new Date().toISOString(),
  finishedAt: null,
  canResume: true,
  sortKey: 0,
  priority: 1,
  media: null,
  segmentProgress: null,
};

describe("DownloadCard selection smoke", () => {
  it("emits a select event with the row id and click modifiers", async () => {
    const { component, getByRole } = render(DownloadCard, {
      props: { download, selected: false },
    });
    const events: unknown[] = [];
    component.$on("select", (event) => events.push(event.detail));

    await fireEvent.click(getByRole("checkbox"));
    await fireEvent.click(getByRole("checkbox"), { shiftKey: true });

    // A plain checkbox click toggles the row; Shift+click extends a range.
    expect(events).toEqual([
      { id: "row-1", shift: false, ctrlOrMeta: true },
      { id: "row-1", shift: true, ctrlOrMeta: false },
    ]);
  });
});
