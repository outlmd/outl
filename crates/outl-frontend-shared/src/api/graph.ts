/**
 * Wire types and the command wrappers for the page graph: every page a
 * node, every page that mentions another an edge.
 *
 * Its own file because `commands.ts` and `types.ts` are at their size
 * ratchet; listed in the wire-mirror files
 * (`outl-tauri-shared/tests/ts_parser`), so the key sets here are pinned
 * against the Rust DTOs rather than trusted.
 *
 * **Nothing here decides what links to what.** Edges come from
 * `outl_actions::BacklinkIndex::page_graph`, the same index the
 * backlinks panel reads; `tag` is decided in Rust so a node's colour
 * cannot depend on which client draws it; and the local graph is
 * `PageGraph::neighborhood`, asked for with `focus` / `depth` /
 * `journals` rather than cut out of the global one here.
 */

import { invoke } from "@tauri-apps/api/core";

import type { PageKind, PageView } from "./types";

/** One page. Mirrors `outl_actions::GraphNode`. */
export interface GraphNode {
  slug: string;
  title: string;
  kind: PageKind;
  /** Linked to, and only ever by `#tag`. */
  tag: boolean;
  /** Distinct neighbours, in and out, over the **whole** graph: a node
   * is the same size in the local view as in the global one. */
  degree: number;
}

/** One link, by index into `PageGraph.nodes`. Mirrors `outl_actions::GraphEdge`. */
export interface GraphEdge {
  /** The citing page. */
  source: number;
  /** The cited page. */
  target: number;
  /** Distinct blocks on `source` that mention `target`. */
  weight: number;
  /** Every one of those blocks names `target` only as a `#tag`. */
  tag_only: boolean;
}

/**
 * The graph. Mirrors `outl_actions::PageGraph`: nodes sorted by slug,
 * edges by `(source, target)`, so two calls over the same workspace
 * return the same arrays.
 */
export interface PageGraph {
  nodes: GraphNode[];
  edges: GraphEdge[];
}

/**
 * Every page and every link, or, with `focus`, the pages within `depth`
 * hops of it (default 1, clamped to 1..=3 by the backend).
 *
 * `journals: false` leaves journal days out, before the local walk, so
 * no hop goes through a hidden day (`PageGraph::without_journals`); a
 * journal `focus` keeps itself. Omitted keeps them.
 *
 * An unknown `focus` resolves to an empty graph, never a rejection: the
 * page may have been deleted between the click and the fetch. The call
 * runs off the IPC thread; a cold one reads every `.md` once and warms
 * the backlinks panel too.
 */
export function graphSnapshot(
  focus?: string | null,
  depth?: number | null,
  journals?: boolean | null,
): Promise<PageGraph> {
  return invoke<PageGraph>("graph_snapshot", {
    focus: focus ?? null,
    depth: depth ?? null,
    journals: journals ?? null,
  });
}

/**
 * Open a node's page or journal only if it still exists. Rejects with
 * "page `<slug>` not found" instead of creating one: the slug came from
 * a snapshot, and a peer may have deleted or renamed the page since.
 */
export function openExistingPage(slug: string): Promise<PageView> {
  return invoke<PageView>("open_existing_page", { slug });
}
