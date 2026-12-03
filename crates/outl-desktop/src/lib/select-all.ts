/**
 * Edit → Select All on macOS: the text of the focused field, or every
 * block when no field has focus.
 *
 * The native menu (`src-tauri/src/menu.rs`) carries a custom item with
 * `CmdOrCtrl+A` instead of `PredefinedMenuItem::select_all`, because the
 * predefined one sends AppKit's `selectAll:` to the webview, which
 * selects the whole window: sidebar, header and every row as page text.
 * The item only emits `menu://select-all`; what it means is decided here.
 *
 * The keyboard reaches the same two outcomes by another road. In Normal
 * and Visual the dispatcher resolves `Cmd/Ctrl+A` to `SelectAllBlocks`
 * and `preventDefault`s it, so WKWebView never hands the key to the menu.
 * In a textarea the catalog has no row, the key falls through, and the
 * menu item fires with the field focused. Either way the user gets the
 * native field's select-all or the block range, never the page.
 *
 * Windows and Linux have no menu bar, so the event never fires there and
 * the dispatcher plus the field's own select-all cover the chord.
 */
import { listen } from "@tauri-apps/api/event";

import { detectMode } from "./mode";
import type { ActionHandlers } from "./shortcuts";

/** Event `menu.rs` emits (`SELECT_ALL_EVENT`, pinned on that side). */
export const MENU_SELECT_ALL_EVENT = "menu://select-all";

/** Select the whole text of the focused field. Returns whether one had focus. */
function selectFocusedField(): boolean {
  const el = document.activeElement;
  if (el instanceof HTMLTextAreaElement || el instanceof HTMLInputElement) {
    el.select();
    return true;
  }
  if (el instanceof HTMLElement && el.isContentEditable) {
    window.getSelection()?.selectAllChildren(el);
    return true;
  }
  return false;
}

/**
 * Run Select All from the menu. A focused field wins; an open overlay
 * with nothing focused gets nothing, because the blocks behind a modal
 * are not what the user is looking at.
 */
export function runMenuSelectAll(handlers: ActionHandlers): void {
  if (selectFocusedField()) return;
  if (detectMode() === "overlay") return;
  void handlers.SelectAllBlocks?.();
}

/**
 * Listen for the menu item. Returns a synchronous teardown, so the
 * dispatcher can drop it with its own `keydown` listener; a listener
 * that resolves after teardown is detached on arrival.
 */
export function installMenuSelectAll(handlers: ActionHandlers): () => void {
  let unlisten: (() => void) | null = null;
  let disposed = false;
  listen<null>(MENU_SELECT_ALL_EVENT, () => runMenuSelectAll(handlers))
    .then((u) => {
      if (disposed) u();
      else unlisten = u;
    })
    .catch((err: unknown) => {
      // No event bridge (a test host, a browser preview): the menu cannot
      // fire there either, so there is nothing to lose but the log line.
      console.warn("[select-all] menu listener not installed", err);
    });
  return () => {
    disposed = true;
    unlisten?.();
    unlisten = null;
  };
}
