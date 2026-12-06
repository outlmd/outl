import { editBlock, toggleTodo } from "@outl/shared/api/commands";
import { openExistingPage } from "@outl/shared/api/graph";
import type { BlockNode, PageView } from "@outl/shared/api/types";
import { needsReveal, readStreamPin } from "@outl/shared/journal-stream";
import { batch, createEffect, on } from "solid-js";
import { unwrap } from "solid-js/store";

import type { StreamIntent } from "../components/StreamPreviewRow";
import {
  anchorSlug,
  discardHeldReconcile,
  dropSnapshot,
  focusedSlug,
  heldReconcile,
  holdReconcile,
  recordSnapshot,
  setFocusedSlug,
} from "./journal-stream-store";
import { navRecorder } from "./nav-history";
import { applyPageState } from "./page-view";
import { appState, setAppState } from "./store";
import { applyViewIfCurrent } from "./view-guard";

/**
 * Moving the one editable day of the journal stream.
 *
 * `activate` is synchronous on purpose: the clicked block is selected and
 * (for `edit`) in edit mode in the same turn, so a key typed right after the
 * click already lands in the right block of the right page. The real read
 * (`openExistingPage`) trails in the background and only reconciles.
 *
 * It never calls `applyView`: that runs `runAutoRunBlocks`, and scrolling or
 * focusing a day must not execute anything.
 */

/** Where `activate` finds the preview of a day that is not focused yet. */
export interface StreamFocusHooks {
  dayView?: (slug: string) => PageView | undefined;
  /** A day vanished (peer delete): drop it from the stream model. */
  onDayGone?: (slug: string) => void;
}

let hooks: StreamFocusHooks = {};

export function setStreamFocusHooks(next: StreamFocusHooks): void {
  hooks = next;
}

function containsBlock(blocks: BlockNode[], id: string): boolean {
  return blocks.some((b) => b.id === id || containsBlock(b.children ?? [], id));
}

/** Ids and slugs are ULIDs and dates; this only guards a stray quote. */
function quoteAttr(v: string): string {
  return v.replace(/["\\]/g, "\\$&");
}

function reportError(e: unknown): void {
  setAppState("lastError", e instanceof Error ? e.message : String(e));
}

/** The text of the block being edited, straight off its textarea. */
function liveDraft(id: string): string | null {
  const el = document.activeElement;
  if (el instanceof HTMLTextAreaElement && el.dataset.blockId === id) return el.value;
  const found = document.querySelector<HTMLTextAreaElement>(
    `textarea[data-block-id="${quoteAttr(id)}"]`,
  );
  return found ? found.value : null;
}

/** Commit the draft against the page it was typed on, not the one about to open. */
function flushDraft(pageId: string): void {
  const id = appState.editingBlockId;
  if (!id) return;
  const text = liveDraft(id);
  if (text === null) return;
  void editBlock(pageId, id, text)
    // The reply is for the old day: the guard drops it once the swap landed.
    .then((view) => applyViewIfCurrent(pageId, view))
    .catch(reportError);
}

function inNav(fn: () => void): void {
  const nav = navRecorder();
  if (nav) nav.suppress(fn);
  else fn();
}

function isPageNotFound(e: unknown): boolean {
  return /not found/i.test(e instanceof Error ? e.message : String(e));
}

async function fallBackToAnchor(gone: string): Promise<void> {
  const anchor = anchorSlug();
  hooks.onDayGone?.(gone);
  dropSnapshot(gone);
  discardHeldReconcile();
  setAppState("lastError", `${gone} no longer exists, back to ${anchor ?? "the journal"}`);
  if (!anchor || anchor === gone) return;
  try {
    const view = await openExistingPage(anchor);
    inNav(() =>
      batch(() => {
        setFocusedSlug(anchor);
        applyPageState(view);
      }),
    );
  } catch (e) {
    reportError(e);
  }
}

/**
 * Fold the real read of the focused day into the store.
 *
 * Ids come from the `.md` plus sidecar here, from the tree in the preview.
 * When they agree the keyed reconcile remounts nothing. When the sidecar
 * diverged and the block under edit is not in the reply, the outline is held
 * back (the draft commits to the tree's id, which is the live one) and only
 * the banners land.
 */
function reconcile(slug: string, view: PageView): void {
  if (focusedSlug() !== slug || appState.page?.slug !== slug) return;
  const live = appState.editingBlockId ?? appState.selectedBlockId;
  const diverged = live !== null && !containsBlock(view.outline, live);
  if (diverged && appState.editingBlockId !== null) {
    holdReconcile(view);
    setAppState({
      parseWarnings: view.warnings ?? [],
      mdAheadOfLog: view.md_ahead_of_log ?? appState.mdAheadOfLog,
    });
    return;
  }
  applyPageState(view);
}

/** Reapply the held-back outline once the editor closes. Install once, under a root. */
export function installStreamFocusEffect(): void {
  createEffect(
    on(
      () => appState.editingBlockId,
      (editing) => {
        const view = heldReconcile();
        if (editing !== null || !view) return;
        discardHeldReconcile();
        if (appState.page?.id === view.page.id) applyPageState(view);
      },
    ),
  );
}

function backgroundOpen(slug: string): void {
  void openExistingPage(slug)
    .then((view) => reconcile(slug, view))
    .catch((e) => {
      if (focusedSlug() !== slug) return;
      if (isPageNotFound(e)) void fallBackToAnchor(slug);
      else reportError(e);
    });
}

function applyIntent(blockId: string | null, pageId: string, intent: StreamIntent): void {
  if (blockId === null) return;
  if (intent === "edit") {
    setAppState("editingBlockId", blockId);
  } else if (intent === "toggle-todo") {
    void toggleTodo(pageId, blockId)
      .then((view) => applyViewIfCurrent(pageId, view))
      .catch(reportError);
  }
}

/**
 * Make `slug` the focused day, with `blockId` selected.
 *
 * `blockId` is `null` for a day with no blocks (a fresh today): it takes
 * focus with nothing selected. Returns `false` when the day has nothing to
 * show yet (no preview and no snapshot), in which case nothing moved and
 * the caller can load it first.
 */
export function activate(
  slug: string,
  blockId: string | null,
  intent: StreamIntent,
): boolean {
  const current = appState.page;
  if (current && current.slug === slug) {
    setAppState("selectedBlockId", blockId);
    applyIntent(blockId, current.id, intent);
    return true;
  }
  const view = hooks.dayView?.(slug);
  if (!view) return false;

  if (current) {
    flushDraft(current.id);
    recordSnapshot(current.slug, {
      page: structuredClone(unwrap(current)),
      outline: structuredClone(unwrap(appState.outline)),
    });
  }
  inNav(() =>
    batch(() => {
      // Selection first: the page-change effect's `snap()` then finds it
      // inside the new outline and keeps it.
      setAppState("selectedBlockId", blockId);
      setAppState("editingBlockId", null);
      setFocusedSlug(slug);
      dropSnapshot(slug);
      applyPageState(view);
    }),
  );
  applyIntent(blockId, view.page.id, intent);
  backgroundOpen(slug);
  return true;
}

function scrollParent(el: HTMLElement): HTMLElement | null {
  for (let p = el.parentElement; p; p = p.parentElement) {
    const overflow = getComputedStyle(p).overflowY;
    if (overflow === "auto" || overflow === "scroll") return p;
  }
  return null;
}

/**
 * Bring the selected block into view before a key mutates it.
 *
 * `j`/`k` and clicks keep it visible, but `dd`, `o` or `p` can fire after the
 * user scrolled the focused day away; the edit would otherwise happen
 * off screen.
 */
export function ensureFocusedVisible(): boolean {
  const id = appState.editingBlockId ?? appState.selectedBlockId;
  if (!id) return false;
  const el = document.querySelector<HTMLElement>(`[data-block-id="${quoteAttr(id)}"]`);
  if (!el) {
    const slug = focusedSlug();
    const heading = slug
      ? document.querySelector<HTMLElement>(`[data-stream-section="${quoteAttr(slug)}"]`)
      : null;
    heading?.scrollIntoView({ block: "start" });
    return false;
  }
  const rect = el.getBoundingClientRect();
  const scroller = scrollParent(el);
  const box = scroller?.getBoundingClientRect() ?? {
    top: 0,
    bottom: window.innerHeight,
  };
  // The pinned day heading covers the top of the scroller: a row under it
  // is not visible, and `dd` on it would edit what the reader cannot see.
  if (needsReveal(rect, box, readStreamPin(scroller))) el.scrollIntoView({ block: "nearest" });
  return true;
}
