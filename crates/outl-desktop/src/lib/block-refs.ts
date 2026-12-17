/**
 * Which block's "referenced by" popover is open, if any.
 *
 * A module signal rather than component state because two things open it:
 * a click on the row's count and the `g b` chord, which only knows the
 * selected block id. It is deliberately **not** an `appState.*Open` flag:
 * `find-session.ts` counts those as modals, and this popover is anchored
 * to a row, not laid over the page.
 */

import { createSignal } from "solid-js";

import { appState } from "./store";

const [openBlockId, setOpenBlockId] = createSignal<string | null>(null);

export { openBlockId };

/** Citations of a block, 0 when nobody cites it. */
export function blockRefCount(id: string): number {
  return appState.blockRefCounts[id] ?? 0;
}

/** Open the popover on `id`, or close it when it is already there. */
export function toggleBlockRefs(id: string): void {
  setOpenBlockId((cur) => (cur === id ? null : id));
}

/** Open the popover on `id` and leave it open when it already is. */
export function showBlockRefs(id: string): void {
  setOpenBlockId(id);
}

/** Close the popover, but only if it is still on `id`: a stale cleanup must not close another block's. */
export function closeBlockRefs(id: string): void {
  setOpenBlockId((cur) => (cur === id ? null : cur));
}
