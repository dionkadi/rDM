import { beforeEach, describe, expect, it } from "vitest";
import { get } from "svelte/store";
import {
  clearSelection,
  deselectOne,
  hasSelection,
  lastSelectedId,
  pruneSelection,
  selectAll,
  selectOne,
  selectRange,
  selectedIds,
  toggleSelect,
} from "./ui";

const ids = ["a", "b", "c", "d"];

beforeEach(() => clearSelection());

describe("bulk selection state machine", () => {
  it("selects one row, tracks the anchor, and toggles without changing others", () => {
    selectOne("a");
    selectOne("b");
    expect([...get(selectedIds)].sort()).toEqual(["a", "b"]);
    expect(get(lastSelectedId)).toBe("b");
    expect(get(hasSelection)).toBe(true);

    expect(toggleSelect("a")).toBe(false);
    expect([...get(selectedIds)]).toEqual(["b"]);
    expect(get(lastSelectedId)).toBe("a");

    expect(toggleSelect("a")).toBe(true);
    expect([...get(selectedIds)].sort()).toEqual(["a", "b"]);
    expect(get(lastSelectedId)).toBe("a");
  });

  it("adds and removes a contiguous range anchored at the last touched row", () => {
    selectOne("b");
    selectRange(ids, "b", "d", true);
    expect([...get(selectedIds)].sort()).toEqual(["b", "c", "d"]);
    expect(get(lastSelectedId)).toBe("d");

    selectRange(ids, "d", "b", false);
    expect([...get(selectedIds)]).toEqual([]);
    expect(get(lastSelectedId)).toBe("b");

    selectAll(ids);
    selectRange(ids, "d", "b", false);
    expect([...get(selectedIds)].sort()).toEqual(["a"]);
  });

  it("falls back to one-row behaviour without a usable anchor or on an unknown row", () => {
    selectRange(ids, null, "c", true);
    expect([...get(selectedIds)]).toEqual(["c"]);
    selectRange(ids, "c", "c", true);
    expect([...get(selectedIds)]).toEqual(["c"]);
    selectRange(ids, "c", "c", false);
    expect([...get(selectedIds)]).toEqual([]);
    selectRange(ids, null, "d", false);
    expect([...get(selectedIds)]).toEqual([]);
    selectRange(ids, "a", "missing", true);
    expect([...get(selectedIds)]).toEqual([]);
    selectOne("a");
    selectRange(ids, "a", "missing", false);
    expect([...get(selectedIds)]).toEqual(["a"]);
  });

  it("select-all, deselect, clear and prune keep the anchor coherent", () => {
    selectAll(ids);
    expect([...get(selectedIds)].sort()).toEqual(ids);
    expect(get(lastSelectedId)).toBe("d");

    deselectOne("d");
    expect([...get(selectedIds)].sort()).toEqual(["a", "b", "c"]);
    expect(get(lastSelectedId)).toBeNull();

    pruneSelection(new Set(["a", "c", "z"]));
    expect([...get(selectedIds)].sort()).toEqual(["a", "c"]);

    clearSelection();
    expect(get(selectedIds).size).toBe(0);
    expect(get(lastSelectedId)).toBeNull();
    expect(get(hasSelection)).toBe(false);
  });
});
