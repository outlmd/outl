import { describe, expect, it } from "vitest";

import { moveItem, rowShift, targetIndex } from "./toolbar-reorder";

// Four 50px rows, midpoints at 25, 75, 125, 175.
const mids = [25, 75, 125, 175];

describe("targetIndex", () => {
  it("stays put while the pointer is between its neighbours' midpoints", () => {
    expect(targetIndex(75, mids, 1)).toBe(1);
    expect(targetIndex(26, mids, 1)).toBe(1);
    expect(targetIndex(124, mids, 1)).toBe(1);
  });

  it("moves past a row once the pointer crosses its midpoint", () => {
    expect(targetIndex(126, mids, 1)).toBe(2);
    expect(targetIndex(24, mids, 1)).toBe(0);
  });

  it("clamps to the ends", () => {
    expect(targetIndex(-500, mids, 2)).toBe(0);
    expect(targetIndex(900, mids, 0)).toBe(3);
  });
});

describe("reorder helpers", () => {
  it("moves an item without touching the input", () => {
    const list = ["a", "b", "c"];
    expect(moveItem(list, 0, 2)).toEqual(["b", "c", "a"]);
    expect(moveItem(list, 2, 0)).toEqual(["c", "a", "b"]);
    expect(list).toEqual(["a", "b", "c"]);
  });

  it("shifts only the rows between origin and target", () => {
    expect([0, 1, 2, 3].map((i) => rowShift(i, 0, 2, 50))).toEqual([0, -50, -50, 0]);
    expect([0, 1, 2, 3].map((i) => rowShift(i, 3, 1, 50))).toEqual([0, 50, 50, 0]);
  });
});
