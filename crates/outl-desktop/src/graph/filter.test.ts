import { describe, expect, it } from "vitest";

import type { GraphNode, PageGraph } from "@outl/shared/api/graph";

import { graphTotals, listRows } from "./filter";

function node(slug: string, degree = 0, kind: GraphNode["kind"] = "page"): GraphNode {
  return { slug, title: slug.toUpperCase(), kind, tag: false, degree };
}

// a → 2026-07-20 (journal) → b, a → b, c alone.
const G: PageGraph = {
  nodes: [node("a", 2), node("b", 2), node("c"), node("2026-07-20", 2, "journal")],
  edges: [
    { source: 0, target: 3, weight: 1, tag_only: false },
    { source: 3, target: 1, weight: 1, tag_only: false },
    { source: 0, target: 1, weight: 2, tag_only: true },
  ],
};

describe("graphTotals", () => {
  it("counts pages, links and pages with no link in this graph", () => {
    expect(graphTotals(G)).toEqual({ pages: 4, links: 3, isolated: 1 });
    // `degree` is global; "without links" is about what is drawn: `b`
    // has degree 2 and no edge here.
    const cut: PageGraph = { nodes: G.nodes.slice(0, 3), edges: [] };
    expect(graphTotals(cut)).toEqual({ pages: 3, links: 0, isolated: 3 });
  });
});

describe("listRows", () => {
  it("orders by degree, then title, and keeps each node's index", () => {
    const { rows, total } = listRows(G, "", 200);
    expect(rows.map((r) => [r.i, r.node.slug])).toEqual([
      [3, "2026-07-20"],
      [0, "a"],
      [1, "b"],
      [2, "c"],
    ]);
    expect(total).toBe(4);
  });

  it("filters by title or slug, case-insensitively", () => {
    expect(listRows(G, "  b ", 200).rows.map((r) => r.i)).toEqual([1]);
    expect(listRows(G, "2026", 200).rows.map((r) => r.i)).toEqual([3]);
  });

  it("caps the rows and reports the uncapped total", () => {
    const many: PageGraph = { nodes: Array.from({ length: 250 }, (_, k) => node(`p${k}`)), edges: [] };
    const { rows, total } = listRows(many, "", 200);
    expect(rows).toHaveLength(200);
    expect(total).toBe(250);
  });

  it("list rows match words in any order", () => {
    const g: PageGraph = { nodes: [{ ...node("trip-2024"), title: "Trip 2024" }, node("c")], edges: [] };
    expect(listRows(g, "2024 trip", 10).rows.map((r) => r.node.slug)).toEqual(["trip-2024"]);
  });

  it("list rows ignore case", () => {
    expect(listRows(G, "2026-07-20", 10).total).toBe(1);
    expect(listRows(G, "A", 10).rows.map((r) => r.node.slug)).toEqual(["a"]);
  });
});
