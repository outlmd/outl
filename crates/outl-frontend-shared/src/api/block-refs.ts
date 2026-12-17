/**
 * Incoming block references: how many blocks cite each block of a page,
 * and which ones.
 *
 * Their own file so `commands.ts` stays at its size baseline, the move
 * `backlinks.ts` made. Nothing here decides what counts: both commands
 * read `outl_actions::block_refs` over the shared disk index, and the
 * count is distinct citing blocks, `((blk-...))` and `!((blk-...))`
 * alike.
 */

import { invoke } from "@tauri-apps/api/core";

import type { Backlink } from "./types";

/**
 * Incoming reference count per block id, for every id asked about that
 * is cited at least once. A block nobody cites is **absent**, never `0`.
 * One call per outline, never one per block.
 */
export function blockRefCounts(ids: string[]): Promise<Record<string, number>> {
  return invoke<Record<string, number>>("block_ref_counts", { ids });
}

/**
 * The blocks citing `id`, as the same rows the page backlinks panel
 * draws. Lazy: ask only when the user opens the count.
 */
export function blockRefBacklinks(id: string): Promise<Backlink[]> {
  return invoke<Backlink[]>("block_ref_backlinks", { id });
}
