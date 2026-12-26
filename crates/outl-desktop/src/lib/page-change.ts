import { createEffect, on } from "solid-js";

import type { BlockNode } from "@outl/shared/api/types";

import { appState, setAppState } from "./store";

function containsBlock(blocks: BlockNode[], id: string): boolean {
  for (const b of blocks) {
    if (b.id === id) return true;
    if (b.children.length > 0 && containsBlock(b.children, id)) return true;
  }
  return false;
}

// `setOutline` reconciles in place, so the array identity never changes;
// walking the ids is what subscribes the effect to an outline replacement.
function outlineIds(blocks: BlockNode[], out: string[] = []): string[] {
  for (const b of blocks) {
    out.push(b.id);
    outlineIds(b.children, out);
  }
  return out;
}

/**
 * What opening a page throws away: the zoom, a cursor parked on a
 * backlink row, and an editor open on one.
 *
 * All three are statements about the page the user was looking at, so
 * all three are wrong the moment another page (or the same page, asked
 * for again) is on screen.
 *
 * `editingBacklink` is here because a keyboard navigation does not blur
 * the textarea, so without it the field outlived the page. One block
 * citing two pages is ordinary, so a backlink on the *new* page carrying
 * the same `block_id` would open an autofocusing editor nobody asked
 * for. It is also what keeps `isEditing()` (`lib/mode.ts`) honest after
 * a navigation.
 *
 * **The single owner of that list**, because it has two callers that
 * cannot be merged: the effect below, which notices a page id change
 * however it happened (sidebar, picker, deep link, peer reload landing
 * elsewhere), and the navigation handlers, which know the user *asked*
 * for a page even when it is the one already open. The second case has
 * no id change to notice, which is how `Cmd+J` came to do nothing while
 * zoomed into a block of today's journal.
 *
 * It deliberately does **not** touch `selectedBlockId`: a block the
 * user had selected inside a zoom is still a block on the page they
 * just asked for. The effect re-snaps it when the page genuinely
 * changed.
 */
export function resetForNavigation(): void {
  setAppState("selectedBacklinkBlockId", null);
  setAppState("editingBacklink", null);
  setAppState("focusBlockId", null);
}

/**
 * Reset per-page view state when the *page id* changes, and only then.
 *
 * Keyed with `on(() => appState.page?.id)`: `applyView` replaces the page
 * object on every commit, and `setOutline` replaces the outline, so a bare
 * effect reading them re-ran after each edit and dropped the block zoom
 * (`focusBlockId`). `on` makes the callback untracked, so `outline` and
 * `selectedBlockId` are read without becoming dependencies — which also
 * keeps j/k selection changes from re-triggering a snap to the first block.
 *
 * Not deferred: the first load still selects the first block.
 */
export function installPageChangeEffect(): void {
  // `applyView` writes the page and the outline as separate store writes, so
  // the effect also tracks the outline: the stale selection a page-first
  // write leaves behind is fixed when the outline lands. Navigation resets
  // only run when the page id differs from the last one seen.
  let lastPageId: string | null | undefined = undefined;
  createEffect(
    on([() => appState.page?.id, () => outlineIds(appState.outline)], ([pageId]) => {
      const outline = appState.outline;
      const current = appState.selectedBlockId;
      const snap = () => {
        if (outline.length === 0) {
          setAppState("selectedBlockId", null);
        } else if (current === null || !containsBlock(outline, current)) {
          setAppState("selectedBlockId", outline[0].id);
        }
      };
      const samePage = lastPageId !== undefined && (pageId ?? null) === lastPageId;
      lastPageId = pageId ?? null;
      if (samePage) {
        // Commit or late outline: keep zoom and backlink selection, only
        // repair a selection that no longer exists.
        if (pageId && current !== null && !containsBlock(outline, current)) snap();
        return;
      }
      if (!pageId) {
        setAppState("selectedBlockId", null);
        setAppState("selectedBacklinkBlockId", null);
        return;
      }
      // A new page lands the cursor on the outline (never a stale
      // backlink) and drops any zoom held on the previous page.
      resetForNavigation();
      snap();
    }),
  );
}

/**
 * Scroll a single page back to the top when the page id changes.
 *
 * The scroller outlives navigation and the property band scrolls inside
 * it, so without this the next page could open with its band already out
 * of view. Synchronous on purpose: a jump to a block reveals it from a
 * microtask and still wins. The journal stream (`enabled` false) owns its
 * own scroll position.
 */
export function installScrollResetEffect(
  scroller: () => HTMLElement | undefined,
  enabled: () => boolean,
): void {
  createEffect(
    on(
      () => appState.page?.id,
      () => {
        const el = scroller();
        if (el && enabled()) el.scrollTop = 0;
      },
      { defer: true },
    ),
  );
}
