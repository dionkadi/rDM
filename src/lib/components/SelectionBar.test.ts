import { beforeEach, describe, expect, it } from "vitest";
import { fireEvent, render } from "@testing-library/svelte";
import { get } from "svelte/store";
import SelectionBar from "./SelectionBar.svelte";
import { downloads } from "../stores/downloads";
import { clearSelection, hasSelection, selectOne, selectedIds } from "../stores/ui";
import type { Download } from "../types";

function row(id: string, status: Download["status"] = "downloading"): Download {
  return {
    id,
    url: `https://cdn.test/${id}.bin`,
    filename: `${id}.bin`,
    savePath: `/downloads/${id}.bin`,
    totalSize: 1000,
    downloaded: 500,
    status,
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
}

describe("SelectionBar bulk-action smoke", () => {
  beforeEach(() => {
    downloads.set([row("a"), row("b", "completed")]);
    clearSelection();
  });

  it("hides itself when nothing is selected", () => {
    const { container } = render(SelectionBar, { props: { ffmpegState: null } });
    expect(container.querySelector('[role="toolbar"]')).toBeNull();
  });

  it("dispatches one bulk action with every selected id", async () => {
    selectOne("a");
    selectOne("b");
    const { component, getByRole } = render(SelectionBar, { props: { ffmpegState: null } });
    const actions: unknown[] = [];
    component.$on("action", (event) => actions.push(event.detail));

    await fireEvent.click(getByRole("button", { name: "Pause" }));
    expect(actions).toEqual([{ type: "pause", ids: ["a", "b"] }]);
  });

  it("clears the selection from the close button", async () => {
    selectOne("a");
    const { getByLabelText } = render(SelectionBar, { props: { ffmpegState: null } });
    await fireEvent.click(getByLabelText("Clear selection"));
    expect(get(selectedIds).size).toBe(0);
    expect(get(hasSelection)).toBe(false);
  });

  it("opens the inline limit editor and applies a per-download cap", async () => {
    selectOne("a");
    const { component, getByRole, getByLabelText } = render(SelectionBar, {
      props: { ffmpegState: null },
    });
    const actions: unknown[] = [];
    component.$on("action", (event) => actions.push(event.detail));

    await fireEvent.click(getByRole("button", { name: "Limit" }));
    const input = getByLabelText("Speed limit in MB per second");
    await fireEvent.input(input, { target: { value: "5" } });
    await fireEvent.click(getByRole("button", { name: "Apply speed limit" }));
    expect(actions).toEqual([
      { type: "set-limit", ids: ["a"], limit: 5 * 1024 * 1024 },
    ]);
  });
});
