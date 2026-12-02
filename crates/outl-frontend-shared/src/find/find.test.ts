import { describe, expect, it } from "vitest";

import type { BlockNode } from "../api/types";
import {
  findInBlocks,
  landingIndex,
  segmentsToRanges,
  stepIndex,
} from "./index";

function b(id: string, text: string, children: BlockNode[] = [], extra: Partial<BlockNode> = {}): BlockNode {
  return { id, text, todo: null, tokens: [], collapsed: false, properties: [], children, ...extra };
}

describe("findInBlocks", () => {
  it("matches the TODO prefix, which is raw text", () => {
    const got = findInBlocks([b("a", "call mom", [], { todo: "TODO" })], "todo");
    expect(got.hits).toEqual([{ blockId: "a", flat: 0, start: 0, end: 4, hidden: false }]);
  });

  it("counts a hit under a collapsed block as folded", () => {
    const roots = [
      b("p", "parent", [b("c", "needle", [b("g", "needle")])], { collapsed: true }),
      b("q", "needle"),
    ];
    const got = findInBlocks(roots, "needle");
    expect(got.hits.map((h) => [h.blockId, h.hidden])).toEqual([
      ["c", true],
      ["g", true],
      ["q", false],
    ]);
    expect(got.folded).toBe(2);
  });

  it("finds the origin's preorder position in the same walk", () => {
    const roots = [b("a", "x", [b("b", "y")]), b("c", "z")];
    expect(findInBlocks(roots, "q", "c").originFlat).toBe(2);
    expect(findInBlocks(roots, "q", "gone").originFlat).toBeNull();
    expect(findInBlocks(roots, "", "b").originFlat).toBe(1);
  });

  it("an empty query has no hits", () => {
    expect(findInBlocks([b("a", "abc")], "").hits).toEqual([]);
  });
});

describe("landingIndex", () => {
  const hit = (flat: number, start: number, hidden = false) => ({
    blockId: `b${flat}`,
    flat,
    start,
    end: start + 1,
    hidden,
  });

  it("prefers a visible hit at or after the origin", () => {
    expect(landingIndex({ hits: [hit(0, 0), hit(2, 0, true), hit(3, 0)], originFlat: 1 }, 0)).toBe(2);
  });

  it("reads the caret inside the origin block", () => {
    expect(landingIndex({ hits: [hit(1, 0), hit(1, 6)], originFlat: 1 }, 3)).toBe(1);
  });

  it("starts at the top, caret ignored, without an origin block", () => {
    expect(landingIndex({ hits: [hit(0, 0), hit(0, 6)], originFlat: null }, 3)).toBe(0);
  });

  it("falls back to a folded hit when nothing visible matches", () => {
    expect(landingIndex({ hits: [hit(2, 0, true)], originFlat: 0 }, 0)).toBe(0);
  });

  it("has nothing to land on without hits", () => {
    expect(landingIndex({ hits: [], originFlat: null }, 0)).toBeNull();
  });
});

describe("stepIndex", () => {
  it("wraps both ways", () => {
    expect(stepIndex(3, 2, true)).toBe(0);
    expect(stepIndex(3, 0, false)).toBe(2);
    expect(stepIndex(3, null, false)).toBe(0);
    expect(stepIndex(0, null, true)).toBeNull();
  });
});

describe("segmentsToRanges", () => {
  it("maps a range inside one node", () => {
    expect(segmentsToRanges(["hello world"], [[6, 11]])).toEqual([
      { startNode: 0, startOffset: 6, endNode: 0, endOffset: 11 },
    ]);
  });

  it("maps a range across node boundaries", () => {
    // "foo " | "bar" | " baz": "o bar b" spans all three.
    expect(segmentsToRanges(["foo ", "bar", " baz"], [[2, 9]])).toEqual([
      { startNode: 0, startOffset: 2, endNode: 2, endOffset: 2 },
    ]);
  });

  it("starts at the next node and ends at the previous one on a boundary", () => {
    expect(segmentsToRanges(["ab", "cd"], [[2, 4]])).toEqual([
      { startNode: 1, startOffset: 0, endNode: 1, endOffset: 2 },
    ]);
    expect(segmentsToRanges(["ab", "cd"], [[0, 2]])).toEqual([
      { startNode: 0, startOffset: 0, endNode: 0, endOffset: 2 },
    ]);
  });

  it("converts code points to UTF-16 units past a surrogate pair", () => {
    // "😀 abc": the emoji is one code point, two units.
    expect(segmentsToRanges(["😀 abc"], [[2, 5]])).toEqual([
      { startNode: 0, startOffset: 3, endNode: 0, endOffset: 6 },
    ]);
  });

  it("maps many ranges, in order or not, across nodes and surrogate pairs", () => {
    const texts = ["😀a", "", "b😀c", "d"];
    const spans = [
      { startNode: 0, startOffset: 2, endNode: 0, endOffset: 3 },
      { startNode: 2, startOffset: 0, endNode: 2, endOffset: 1 },
      { startNode: 2, startOffset: 3, endNode: 3, endOffset: 1 },
    ];
    expect(segmentsToRanges(texts, [[1, 2], [2, 3], [4, 6]])).toEqual(spans);
    expect(segmentsToRanges(texts, [[4, 6], [1, 2]])).toEqual([spans[2], spans[0]]);
  });

  it("drops a range past the end", () => {
    expect(segmentsToRanges(["ab"], [[1, 5]])).toEqual([]);
  });
});
