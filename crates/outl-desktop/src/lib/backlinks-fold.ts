/**
 * Fold the Backlinks section, from the chord or from the header.
 *
 * `Cmd/Ctrl+Shift+B` and a click on the header are the same gesture and
 * run this one function, so they cannot answer differently. The fold
 * state itself is `@outl/shared/section-fold`'s (one value per workspace,
 * never per page, and it syncs: RFC 0683); this owns what the *cursor*
 * does around it, for a fold this device made and for one a peer did.
 *
 * The gate in `cursor-region.ts` (`sectionOnScreen`) is the safety: a
 * folded section is unreachable, so no row chord can act on a row nothing
 * draws. This is the **landing** and the **draft's commit**, which the
 * gate alone cannot give:
 *
 * - Removing a node from the DOM does not reliably fire `blur`, and a
 *   row editor commits only on blur (`BlockEditor.tsx`). So an open
 *   editor is blurred first, while it is still mounted, and its own
 *   commit saves the draft. A refusal (a peer trashed the block) still
 *   reports through `lastError`; the draft cannot stay on screen in a
 *   section that is no longer drawn, and silent loss was today's answer.
 * - Both backlink fields are cleared together with the cursor landing on
 *   the outline, so an unfold can never bring back an editor while the
 *   cursor is somewhere else (`isEditing()` and `backlinkCursor()` agree).
 *
 * Unfolding never moves the cursor.
 */

import { createEffect, on } from "solid-js";

import type { PageMeta, SectionFolds } from "@outl/shared/api/types";
import {
  hydrateSectionFolds,
  sectionFolded,
  toggleSectionFolded,
  type FoldTicket,
} from "@outl/shared/section-fold";
import { flattenVisible } from "@outl/shared/outline";

import { backlinkCursor } from "./cursor-region";
import { appState, setAppState, visibleRoots } from "./store";

export function toggleBacklinksFold(): void {
  const inSection = cursorInBacklinks();
  if (inSection && !sectionFolded("backlinks")) commitOpenRowEditor();
  const folded = toggleSectionFolded("backlinks");
  if (folded && inSection) landOnOutline();
}

/**
 * A peer's folds arrived with a reopened page (`refreshActivePage`): install
 * them. The landing is `installBacklinksFoldLanding`'s, so it is the same
 * for this path and for any reply that carries a fold.
 *
 * The one thing owed first is the draft: the deferral in `onPeerChange`
 * checks `isEditing()` once, before the reload's awaits, so a row editor
 * can open while the reply is out. It is committed here, while still
 * mounted, exactly as the toggle does. A hydration the ticket voids changes
 * nothing.
 */
export function applyPeerFolds(folds: SectionFolds | null | undefined, ticket: FoldTicket): void {
  if (cursorInBacklinks() && folds?.backlinks && !sectionFolded("backlinks")) {
    commitOpenRowEditor();
  }
  hydrateSectionFolds(folds, ticket);
}

/**
 * A peer reply for `asked`. The folds are the workspace's, not the page's,
 * so they are installed even when focus moved during the round trip (a
 * click on another stream day, the gone-day fallback). Returns whether the
 * reply is still about the open page and may be shown.
 */
export function acceptPeerView(
  asked: PageMeta,
  folds: SectionFolds | null | undefined,
  ticket: FoldTicket,
): boolean {
  applyPeerFolds(folds, ticket);
  return appState.page?.id === asked.id;
}

/**
 * Whenever Backlinks becomes folded with the cursor on a row, leave it on
 * the outline. The fold can arrive from the toggle, a peer refresh, or the
 * reply to another section's write (which carries all three folds), so the
 * landing watches the value instead of the callers. Call once, in a root.
 */
export function installBacklinksFoldLanding(): void {
  createEffect(
    on(
      () => sectionFolded("backlinks"),
      (folded) => {
        const stranded =
          appState.editingBacklink !== null ||
          (appState.selectedBlockId === null && appState.selectedBacklinkBlockId !== null);
        if (folded && stranded) landOnOutline();
      },
    ),
  );
}

function cursorInBacklinks(): boolean {
  return backlinkCursor() !== null || appState.editingBacklink !== null;
}

/** Both backlink fields clear together, so `isEditing()` and `backlinkCursor()` agree. */
function landOnOutline(): void {
  const outline = flattenVisible(visibleRoots());
  setAppState({
    editingBacklink: null,
    selectedBacklinkBlockId: null,
    selectedBlockId: outline[outline.length - 1] ?? null,
  });
}

/** Blur the focused row editor so its own `onBlur` commit runs before it unmounts. */
function commitOpenRowEditor(): void {
  if (appState.editingBacklink === null) return;
  const active = document.activeElement;
  if (active instanceof HTMLElement && active.closest("[data-backlink-row]")) {
    active.blur();
  }
}
