import { batch, createEffect, createSignal, on, onCleanup } from "solid-js";

import { openExistingPage } from "@outl/shared/api/graph";
import type { PageView } from "@outl/shared/api/types";
import { findBlock, rawTextWithTodo } from "@outl/shared/outline";

/** What a tap on a preview row asks of the day once it has focus. */
export type StreamIntent = "edit" | "toggle-todo" | "focus";

/**
 * Everything the stream needs from `Journal`, as accessors and callbacks:
 * the stream never reads a signal it was not handed, and never calls the
 * backend for a mutation (the block ops stay `Journal`'s).
 */
export interface StreamFocusDeps {
  /** The page on screen, the one editable day. */
  view: () => PageView | null;
  editingId: () => string | null;
  /** The day the stream was entered on: where a vanished day falls back to. */
  anchor: () => string | null;
  /** The batch's preview of a day that never had focus. */
  dayView: (slug: string) => PageView | undefined;
  /** `Journal`'s navigation opener: drops the zoom and the selection. */
  openView: (v: PageView) => void;
  /** `Journal`'s `applyView`: a reply about the page already open. */
  applyView: (v: PageView) => void;
  commitEdit: () => Promise<boolean>;
  startEdit: (id: string, initialText: string) => void;
  toggleTodo: (id: string) => void;
  /** A day vanished (a peer deleted it): drop it from the stream model. */
  onDayGone: (slug: string) => void;
  report: (message: string) => void;
}

/**
 * Where a reply the page guard refused goes. Registered by the mounted
 * stream, so `Journal` (which owns the commit) never imports its state.
 */
let refusedReplySink: ((view: PageView) => void) | null = null;

/**
 * A commit's reply landed after focus moved to another day. It is still the
 * freshest read of its own day: when that day now shows as a preview, the
 * preview takes it, or a block saved as focus left would read as unsaved
 * until the day is focused again (and the next edit would be seeded from
 * the stale text).
 */
export function offerRefusedReply(view: PageView): void {
  refusedReplySink?.(view);
}

/** Routes a reply about page `pid`: applied while that page is still open,
 *  otherwise handed to the stream as the left day's fresh snapshot. */
export function replyRouter(
  openPageId: () => string | null,
  apply: (view: PageView) => void,
): (pid: string, view: PageView) => void {
  return (pid, view) => (openPageId() === pid ? apply(view) : offerRefusedReply(view));
}

function isPageNotFound(e: unknown): boolean {
  return /not found/i.test(e instanceof Error ? e.message : String(e));
}

/**
 * Moving the one editable day of the journal stream (mobile).
 *
 * `activate` is **synchronous on purpose**. A tap on a preview block must
 * leave a textarea mounted and focused inside the same gesture, or iOS
 * raises no keyboard (`lib/keyboard-keeper.ts` owns that rule). So the
 * preview the batch already holds becomes the page on screen immediately,
 * and the real read (`openExistingPage`, which also re-projects that day's
 * `.md`) trails in the background and only reconciles.
 *
 * It never reaches for `applyView` on a day it has not been asked to focus,
 * and loading a day writes nothing: the re-projection only runs for a day
 * that gains focus, which costs what opening a page costs today.
 *
 * Must be created inside a Solid owner: it installs one effect.
 */
export function createStreamFocus(deps: StreamFocusDeps, entry: string | null) {
  const [focusedSlug, setFocusedSlug] = createSignal<string | null>(entry);
  /** What a day that lost focus keeps showing as its preview. */
  const [snapshots, setSnapshots] = createSignal<ReadonlyMap<string, PageView>>(new Map());
  /** The real read of the focused day, held back while a draft is open. */
  let pending: PageView | null = null;

  const remember = (v: PageView) => setSnapshots((prev) => new Map(prev).set(v.page.slug, v));
  const forget = (slug: string) =>
    setSnapshots((prev) => {
      if (!prev.has(slug)) return prev;
      const next = new Map(prev);
      next.delete(slug);
      return next;
    });

  const sink = (v: PageView) => {
    if (snapshots().has(v.page.slug)) remember(v);
  };
  refusedReplySink = sink;
  onCleanup(() => {
    if (refusedReplySink === sink) refusedReplySink = null;
  });

  createEffect(
    on(deps.editingId, (editing) => {
      if (editing !== null || !pending) return;
      const view = pending;
      pending = null;
      if (deps.view()?.page.id === view.page.id) deps.applyView(view);
    }),
  );

  function reconcile(slug: string, view: PageView) {
    if (focusedSlug() !== slug || deps.view()?.page.slug !== slug) return;
    if (deps.editingId() !== null) {
      pending = view;
      return;
    }
    pending = null;
    deps.applyView(view);
  }

  async function fallBackToAnchor(gone: string) {
    const anchor = deps.anchor();
    deps.onDayGone(gone);
    forget(gone);
    pending = null;
    deps.report(`${gone} no longer exists, back to ${anchor ?? "the journal"}`);
    if (!anchor || anchor === gone) return;
    try {
      const view = await openExistingPage(anchor);
      batch(() => {
        setFocusedSlug(anchor);
        deps.openView(view);
      });
    } catch (e) {
      deps.report(e instanceof Error ? e.message : String(e));
    }
  }

  function backgroundOpen(slug: string) {
    void openExistingPage(slug)
      .then((view) => reconcile(slug, view))
      .catch((e) => {
        if (focusedSlug() !== slug) return;
        if (isPageNotFound(e)) void fallBackToAnchor(slug);
        else deps.report(e instanceof Error ? e.message : String(e));
      });
  }

  function applyIntent(view: PageView, blockId: string, intent: StreamIntent) {
    if (intent === "focus") return;
    const node = findBlock(view.outline, blockId);
    if (!node) return;
    if (intent === "edit") deps.startEdit(blockId, rawTextWithTodo(node));
    else deps.toggleTodo(blockId);
  }

  /**
   * Make `slug` the focused day with `blockId` as the target of `intent`.
   * Returns `false` when the day has nothing to show yet, in which case
   * nothing moved and the caller can load it first.
   */
  function activate(slug: string, blockId: string, intent: StreamIntent): boolean {
    const current = deps.view();
    if (current?.page.slug === slug) {
      applyIntent(current, blockId, intent);
      return true;
    }
    const target = snapshots().get(slug) ?? deps.dayView(slug);
    if (!target) return false;
    // Sync part only: the draft, the page id and the id are captured before
    // its first await. Its reply is about the old day and is dropped there.
    if (current && deps.editingId() !== null) void deps.commitEdit();
    batch(() => {
      if (current) remember(current);
      setFocusedSlug(slug);
      forget(slug);
      deps.openView(target);
    });
    applyIntent(target, blockId, intent);
    backgroundOpen(slug);
    return true;
  }

  return {
    focusedSlug,
    setFocusedSlug,
    snapshots,
    activate,
    /** A new anchor: every day-scoped fact is forgotten. */
    /**
     * Re-read every preview that is a snapshot, after a reload delivered a
     * peer's ops: a snapshot wins over the batch, so nothing else reaches it.
     */
    async refreshSnapshots(except: string | null) {
      await Promise.all(
        [...snapshots().keys()]
          .filter((slug) => slug !== except)
          .map(async (slug) => {
            try {
              const view = await openExistingPage(slug);
              if (snapshots().has(slug)) remember(view);
            } catch (e) {
              if (isPageNotFound(e)) forget(slug);
            }
          }),
      );
    },
    /** Hand a preview over without focusing it (the anchor after a zoom). */
    seedSnapshot: remember,
    reset(slug: string | null) {
      pending = null;
      batch(() => {
        setFocusedSlug(slug);
        setSnapshots(new Map());
      });
    },
  };
}
