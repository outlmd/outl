/**
 * Unlinked references: blocks naming a page in plain text, and the one
 * gesture that turns such a mention into a `[[link]]`.
 *
 * Its own entry point so nothing on the page-open path asks for it: the
 * scan runs only when the user expands the section.
 */

import { invoke } from "@tauri-apps/api/core";

import type { Backlink, PageView } from "./types";

/** Mirrors `outl_actions::UnlinkedRef` (the backlink is flattened). */
export interface UnlinkedRef extends Backlink {
  /** The mention as written in the block. */
  matched: string;
}

/** Reply from {@link pageUnlinkedReferences}. */
export interface PageUnlinkedReferences {
  /** Sorted by the page's backlinks order, capped by the backend. */
  references: UnlinkedRef[];
  /** How many mentions exist, including the ones past the cap. */
  total: number;
}

export function pageUnlinkedReferences(slug: string): Promise<PageUnlinkedReferences> {
  return invoke<PageUnlinkedReferences>("page_unlinked_references", { slug });
}

/** Link the mention in `blockId` (on `sourceSlug`) to `targetSlug`. */
export function linkUnlinkedReference(
  targetSlug: string,
  sourceSlug: string,
  blockId: string,
): Promise<PageView> {
  return invoke<PageView>("link_unlinked_reference", { targetSlug, sourceSlug, blockId });
}
