import type { PageView, PluginRunReply } from "@outl/shared/api/types";

import { daySnapshots, recordSnapshot } from "./journal-stream-store";
import { isEditing } from "./mode";
import { applyView } from "./outline-navigation";
import { playPluginViews } from "./plugin-views";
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

/** A plugin view was refused only because a block is being edited. */
let refreshDeferred = false;

/**
 * Take the "the screen is behind" flag, clearing it. The shell asks once the
 * edit ends and re-reads the page then (the same drain a peer reload uses).
 */
export function takeDeferredRefresh(): boolean {
  const was = refreshDeferred;
  refreshDeferred = false;
  return was;
}

/**
 * Apply the page view of a plugin reply, which lands seconds after the user
 * asked and may find them elsewhere. Dropped when the page is no longer on
 * screen; deferred (not applied, so the textarea keeps its draft) while a
 * block is being edited, with the catch-up owed once the edit ends.
 */
export function applyPluginView(
  view: PageView,
  apply: (view: PageView) => void = applyView,
): "applied" | "dropped" | "deferred" {
  if (appState.page?.id !== view.page.id) {
    refreshSnapshot(view);
    return "dropped";
  }
  if (isEditing()) {
    refreshDeferred = true;
    return "deferred";
  }
  apply(view);
  return "applied";
}

/**
 * What every plugin reply does. Notifications, errors and overlays are for
 * the user whatever page is open; only the page view is guarded.
 */
export function applyPluginReply(
  reply: PluginRunReply,
  apply: (view: PageView) => void = applyView,
): void {
  for (const note of reply.notifications) setAppState("lastError", note);
  for (const err of reply.errors) setAppState("lastError", `plugin: ${err}`);
  if (reply.view) applyPluginView(reply.view, apply);
  playPluginViews(reply.views);
}
