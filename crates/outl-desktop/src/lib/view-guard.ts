import type { PageView } from "@outl/shared/api/types";

import { daySnapshots, recordSnapshot } from "./journal-stream-store";
import { applyView } from "./outline-navigation";
import { appState, setAppState } from "./store";

/**
 * The single owner of "is this async reply still for the page on screen".
 *
 * A commit, a plugin sweep or a split resolves after the user may have
 * moved on. Applying that reply puts the old page back and steals the
 * focus. In the journal stream that is the common path, not the edge:
 * edit today, click yesterday, today's reply lands while yesterday is open.
 */

/**
 * A refused reply is still the freshest read of its day. When that day
 * lost focus and now shows as a snapshot, the snapshot takes the reply:
 * a draft that committed as focus left would otherwise keep showing its
 * pre-edit text until the day is focused again.
 */
export function refreshSnapshot(view: PageView): void {
  if (!daySnapshots().has(view.page.slug)) return;
  recordSnapshot(view.page.slug, { page: view.page, outline: view.outline });
}

/** Apply `view` only when `pageId` is still the open page. Returns whether it applied. */
export function applyViewIfCurrent(
  pageId: string,
  view: PageView,
  apply: (view: PageView) => void = applyView,
): boolean {
  if (appState.page?.id !== pageId) {
    refreshSnapshot(view);
    return false;
  }
  apply(view);
  return true;
}

/**
 * Apply a reply to a mutation, which is about `view.page`: drop it when
 * that page is no longer the one on screen. Every mutation path that is not
 * a navigation asks this instead of calling `applyView` bare.
 */
export function applyViewIfShown(
  view: PageView,
  apply: (view: PageView) => void = applyView,
): boolean {
  return applyViewIfCurrent(view.page.id, view, apply);
}

/** Leave edit mode only when `id` is still the block being edited. */
export function clearEditingIfStill(id: string): void {
  if (appState.editingBlockId === id) setAppState("editingBlockId", null);
}
