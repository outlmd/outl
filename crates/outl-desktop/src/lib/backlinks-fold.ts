/**
 * Fold the Backlinks section, from the chord or from the header.
 *
 * `Cmd/Ctrl+Shift+B` and a click on the header are the same gesture and
 * run this one function, so they cannot answer differently. The fold
 * state itself is `@outl/shared/section-fold`'s (per-device, never per
 * page); this owns what the *cursor* does around it.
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

import { sectionFolded, toggleSectionFolded } from "@outl/shared/section-fold";
import { flattenVisible } from "@outl/shared/outline";

import { backlinkCursor } from "./cursor-region";
import { appState, setAppState, visibleRoots } from "./store";

export function toggleBacklinksFold(): void {
  const inSection = backlinkCursor() !== null || appState.editingBacklink !== null;
  if (inSection && !sectionFolded("backlinks")) commitOpenRowEditor();
  const folded = toggleSectionFolded("backlinks");
  if (folded && inSection) {
    const outline = flattenVisible(visibleRoots());
    setAppState({
      editingBacklink: null,
      selectedBacklinkBlockId: null,
      selectedBlockId: outline[outline.length - 1] ?? null,
    });
  }
}

/** Blur the focused row editor so its own `onBlur` commit runs before it unmounts. */
function commitOpenRowEditor(): void {
  if (appState.editingBacklink === null) return;
  const active = document.activeElement;
  if (active instanceof HTMLElement && active.closest("[data-backlink-row]")) {
    active.blur();
  }
}
