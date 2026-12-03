/**
 * The right-click menu on a sidebar page row.
 *
 * The same three actions the row's hover buttons offer, under the labels
 * mobile's page sheet uses (`@outl/shared/context-actions`). A row hands
 * in only the callbacks it answers, so a journal, which can be neither
 * renamed nor deleted from here, gets no menu at all.
 */
import { contextActionLabel, isDestructiveAction, type ContextActionId } from "@outl/shared/context-actions";

import { openNativeMenu, type NativeMenuRow } from "./native-menu";
import { setAppState } from "./store";

export interface PageMenuCallbacks {
  onRename?: () => void;
  onMerge?: () => void;
  onDelete?: () => void;
}

export function pageMenuRows(cb: PageMenuCallbacks): NativeMenuRow[] {
  const rows: NativeMenuRow[] = [];
  const add = (id: ContextActionId, run: (() => void) | undefined) => {
    if (run) {
      rows.push({ id, label: contextActionLabel(id), destructive: isDestructiveAction(id), onSelect: run });
    }
  };
  add("renamePage", cb.onRename);
  add("mergePage", cb.onMerge);
  add("deletePage", cb.onDelete);
  return rows;
}

/** A row's `onContextMenu`. Leaves the event alone: the guard cancels it. */
export function openPageMenu(cb: PageMenuCallbacks): void {
  openNativeMenu(pageMenuRows(cb)).catch((err: unknown) =>
    setAppState("lastError", err instanceof Error ? err.message : String(err)),
  );
}
