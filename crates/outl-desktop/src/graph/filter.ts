/**
 * What the graph panel does with a `PageGraph` before showing it: count
 * what is drawn and order the side list.
 *
 * Presentation only. Which page links to which, what a tag page is, what
 * the local graph holds and which journals are hidden are decided in Rust
 * (`outl_actions::BacklinkIndex::page_graph`, `PageGraph::neighborhood`,
 * `PageGraph::without_journals`); nothing here adds or drops an edge.
 * Hiding journals used to live here, after the local walk, and left
 * every page reached only through a hidden day as a dot linked to
 * nothing: the order is the backend's to get right.
 *
 * Eager, unlike the rest of `src/graph/`: the panel needs it before the
 * lazy canvas chunk has loaded, and it imports no d3.
 */

import type { GraphNode, PageGraph } from "@outl/shared/api/graph";
import { matchesQuery, searchQuery } from "@outl/shared/search";

export interface GraphTotals {
  pages: number;
  links: number;
  /** Nodes with no edge **in this graph**. `GraphNode.degree` is the
   *  whole workspace's, so it cannot answer for a filtered view. */
  isolated: number;
}

export function graphTotals(g: PageGraph): GraphTotals {
  const linked = new Uint8Array(g.nodes.length);
  for (const e of g.edges) {
    linked[e.source] = 1;
    linked[e.target] = 1;
  }
  let isolated = 0;
  for (const l of linked) if (l === 0) isolated += 1;
  return { pages: g.nodes.length, links: g.edges.length, isolated };
}

export interface ListRow {
  /** Index into the graph the rows were built from: what the canvas takes. */
  i: number;
  node: GraphNode;
}

/**
 * The side list: nodes matching `query` (every word in the title or slug, any order, case-insensitive),
 * most connected first, capped at `cap`. `total` is the uncapped count, so
 * the panel can say "200 of 1431" rather than hide the tail.
 */
export function listRows(g: PageGraph, query: string, cap: number): { rows: ListRow[]; total: number } {
  const q = searchQuery(query);
  const all: ListRow[] = [];
  g.nodes.forEach((node, i) => {
    if (q && !matchesQuery(q, [node.title, node.slug])) return;
    all.push({ i, node });
  });
  all.sort((a, b) => b.node.degree - a.node.degree || label(a.node).localeCompare(label(b.node)));
  return { rows: all.slice(0, cap), total: all.length };
}

/** What a node is called on screen: its title, or its slug when untitled. */
export function label(n: GraphNode): string {
  return n.title || n.slug;
}
