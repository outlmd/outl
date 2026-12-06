import { whenFirstContent } from "@outl/shared/boot";
import { streamStep, type StreamDir } from "@outl/shared/journal-stream";
import type { BlockNode } from "@outl/shared/api/types";
import { createEffect, on, onCleanup } from "solid-js";
import { createPageKey } from "@outl/shared/navigation";
import { flattenVisible } from "@outl/shared/outline";

import {
  anchorSlug,
  daySnapshots,
  focusedSlug,
  resetStreamSlice,
  setAnchorSlug,
  setFocusedSlug,
  streamEnabled,
} from "./journal-stream-store";
import { activate, ensureFocusedVisible } from "./stream-focus";
import { appState } from "./store";

/**
 * How the keyboard and the history reach the
 * journal stream. The model lives inside `<JournalStream />`; this module
 * is what everything outside it is allowed to ask of it.
 *
 * Moving focus between days is never navigation: `activate` runs under
 * `navRecorder().suppress`, so none of it lands in history.
 */

/** What the stream needs from its model, as the real one answers it. */
export interface StreamNavModel {
  anchor: () => string;
  spine: () => string[];
  exhausted: () => boolean;
  error: () => string | null;
  day: (slug: string) => { status: "ready" | "evicted" | "gone"; view: { outline: BlockNode[] } | null } | undefined;
  loadMore: () => Promise<void>;
  ensureLoaded: (slugs: string[]) => Promise<void>;
}

/**
 * The stream is the surface on a journal, with no zoom, while the
 * preference is on. `<OutlineView />` mounts it on the same condition.
 */
export function streamWanted(): boolean {
  return streamEnabled() && appState.page?.kind === "journal" && appState.focusBlockId === null;
}

let model: StreamNavModel | null = null;

export function setStreamNavModel(next: StreamNavModel | null): void {
  model = next;
}

/** Batches a single step may load before giving up on a day that never shows. */
const MAX_LOADS = 60;

/** True once `target` has something to show, loading older batches to get there. */
async function ensureDay(m: StreamNavModel, target: string): Promise<boolean> {
  for (let i = 0; i < MAX_LOADS; i++) {
    if (target === m.anchor()) return true;
    const d = m.day(target);
    if (d?.status === "ready") return true;
    if (d?.status === "gone") return false;
    if (d?.status === "evicted") {
      await m.ensureLoaded([target]);
      return m.day(target)?.status === "ready";
    }
    if (m.exhausted()) return false;
    await m.loadMore();
    if (m.error()) return false;
  }
  return false;
}

/** Where focus lands on the day it arrives at: `j` enters at the top, `k` at the bottom. */
export type StreamLanding = "first" | "last";

/**
 * The block focus lands on. `null` is a day that is loaded and empty (a
 * fresh today): it still takes focus, with nothing selected. `undefined`
 * is a day with nothing to show yet.
 */
function landingBlockId(
  m: StreamNavModel,
  slug: string,
  landing: StreamLanding,
): string | null | undefined {
  const outline = daySnapshots().get(slug)?.outline ?? m.day(slug)?.view?.outline;
  if (!outline) return undefined;
  if (outline.length === 0) return null;
  if (landing === "first") return outline[0]?.id ?? null;
  const visible = flattenVisible(outline);
  return visible[visible.length - 1] ?? null;
}

/** Quote for an attribute selector; slugs are dates, this guards a stray quote. */
function quote(v: string): string {
  return v.replace(/["\\]/g, "\\$&");
}

/**
 * Bring the focused day's heading to the top of the scroller. The target is
 * the day's section, never its heading: a pinned heading is where it already
 * is, so scrolling to it would do nothing. The section's `scroll-margin-top`
 * cancels the scroller's pin padding, which lands the heading at the top
 * instead of under the previous day's.
 */
export function scrollToFocusedDay(): void {
  const slug = focusedSlug();
  if (!slug) return;
  document
    .querySelector<HTMLElement>(`[data-stream-section="${quote(slug)}"]`)
    ?.scrollIntoView({ block: "start" });
}

/** Focus `slug` on its first block and show it. `false`: nothing to land on. */
function focusDay(m: StreamNavModel, slug: string, landing: StreamLanding = "first"): boolean {
  const id = landingBlockId(m, slug, landing);
  if (id === undefined || !activate(slug, id, "focus")) return false;
  scrollToFocusedDay();
  return true;
}

/**
 * Whether a step toward `dir` has a day to land on, answered without a
 * load: `newer` needs the focused day to be below the anchor, `older`
 * needs a later spine entry or more spine to fetch. A caret that cannot
 * cross must stay with the browser, so asking is how an edge key avoids
 * a commit and a remount for nothing.
 */
export function canStepInStream(dir: StreamDir): boolean {
  const m = model;
  const focused = focusedSlug();
  if (!m || !focused || !streamWanted()) return false;
  const order = [m.anchor(), ...m.spine().filter((s) => m.day(s)?.status !== "gone")];
  const at = order.indexOf(focused);
  if (at < 0) return false;
  return dir === "newer" ? at > 0 : at < order.length - 1 || !m.exhausted();
}

/**
 * `[` / `]` inside the stream: focus the neighbouring day.
 *
 * - `moved`: focus is on the neighbour now.
 * - `end`: `older` ran past the first day of the journal; nothing to do.
 * - `none`: not the stream's call (not mounted, zoomed, or `newer` on the
 *   anchor), so the caller keeps its calendar step.
 * - `stale`: the user moved while a batch loaded (focus, anchor, selection
 *   or the editor changed). Nothing was done, and the caller must not fall
 *   back to a calendar step either.
 *
 * `j` / `k` at the edge of a day call this too, so the keyboard walks the
 * whole stream; `landing` picks the block focus arrives on.
 *
 * Neighbours come from the spine Rust sent, so "older" is the previous day
 * *with content*, and a day not loaded yet is loaded first.
 */
export async function stepInStream(
  dir: StreamDir,
  landing: StreamLanding = "first",
): Promise<"moved" | "end" | "none" | "stale"> {
  const m = model;
  const focused = focusedSlug();
  if (!m || !focused || !streamWanted()) return "none";
  const anchored = anchorSlug();
  const selected = appState.selectedBlockId;
  const editing = appState.editingBlockId;
  const stale = () =>
    focusedSlug() !== focused ||
    anchorSlug() !== anchored ||
    appState.selectedBlockId !== selected ||
    appState.editingBlockId !== editing;
  if (m.spine().length === 0 && !m.exhausted()) {
    await m.loadMore();
    if (stale()) return "stale";
    if (m.error()) return "end";
  }
  // A day that turns out to be gone is skipped by asking again.
  for (let attempt = 0; attempt < 5; attempt++) {
    const order = [m.anchor(), ...m.spine().filter((s) => m.day(s)?.status !== "gone")];
    if (!order.includes(focused)) return "none";
    const target = streamStep(order, focused, dir);
    if (!target) return dir === "older" ? "end" : "none";
    const ready = await ensureDay(m, target);
    if (stale()) return "stale";
    if (ready) return focusDay(m, target, landing) ? "moved" : "none";
    if (m.error()) return "end";
  }
  return "end";
}

/**
 * The slug history records for "where I am".
 *
 * Inside the stream that is the anchor, not the focused day: moving focus
 * is not a place change, and leaving for `[[X]]` then coming back must
 * reopen the day the stream was entered on. The slice only counts when it
 * agrees with the open page; a fresh arrival has not reset it yet.
 */
export function streamLocationSlug(): string | null {
  const slug = appState.page?.slug ?? null;
  const anchor = anchorSlug();
  if (slug && anchor && streamWanted() && focusedSlug() === slug) return anchor;
  return slug;
}

let arrival: string | null = null;

/** Run `apply` as a history reopen of `slug`, so a stream it mounts can resume. */
export function markHistoryArrival(slug: string, apply: () => void): void {
  arrival = slug;
  try {
    apply();
  } finally {
    arrival = null;
  }
}

/**
 * What each anchor last had focused, kept across an unmount **and across
 * a re-anchor** for back / forward: leaving for `[[2026-11-01]]` re-anchors
 * the mounted stream, and Back must still give yesterday its focus.
 */
const focusedByAnchor = new Map<string, string>();

/** Test seam: forget what a previous mount remembered. */
export function resetStreamResume(): void {
  focusedByAnchor.clear();
  arrival = null;
}

/** The day to hand focus back to on a history reopen of `anchor`. */
function resumeTarget(anchor: string): string | null {
  const focused = focusedByAnchor.get(anchor);
  return arrival === anchor && focused && focused !== anchor ? focused : null;
}

/**
 * Wire the mounted stream to the rest of the app. Call once from the
 * component body, after the slice holds the entry day.
 *
 * - registers the model for `[` / `]`;
 * - re-anchors when the open journal day changes under the stream
 *   (quick switcher, calendar, a `[[date]]` ref, `g [` / `g ]`, wake);
 * - on a history reopen of the same anchor, gives focus back to the day
 *   that had it.
 */
export function installStreamNav(opts: {
  entry: string;
  model: StreamNavModel & { reanchor: (slug: string) => Promise<void> };
  scroller: () => HTMLElement | undefined;
  /** The stream re-armed its sentinel after a new spine arrived. */
  onReanchored: () => void;
}): void {
  const { entry, model: m } = opts;
  const resumeFocus = resumeTarget(entry);

  setStreamNavModel(m);
  onCleanup(() => setStreamNavModel(null));

  // Remembered while mounted, so the reset on cleanup cannot erase it.
  createEffect(() => {
    const anchor = anchorSlug();
    const focused = focusedSlug();
    if (anchor && focused) focusedByAnchor.set(anchor, focused);
  });

  // Every arrival at a journal day that is not the focused one starts a new
  // stream there. `activate` sets the focus in the same batch as the page,
  // so moving focus never lands here.
  const pageSlug = createPageKey(
    () => appState.page,
    (p) => p.slug,
  );
  createEffect(
    on(
      pageSlug,
      (slug) => {
        if (!slug || slug === focusedSlug() || appState.page?.kind !== "journal") return;
        const resume = resumeTarget(slug);
        resetStreamSlice();
        setAnchorSlug(slug);
        setFocusedSlug(slug);
        opts.scroller()?.scrollTo?.({ top: 0 });
        void m.reanchor(slug).then(async () => {
          opts.onReanchored();
          if (!resume) return;
          await whenFirstContent();
          if (focusedSlug() !== slug) return;
          const ready = await ensureDay(m, resume);
          // The user may have moved while the day loaded.
          if (ready && focusedSlug() === slug && appState.editingBlockId === null) {
            focusDay(m, resume);
          }
        });
      },
      { defer: true },
    ),
  );

  if (resumeFocus) {
    void whenFirstContent().then(async () => {
      if (focusedSlug() !== entry) return;
      const ready = await ensureDay(m, resumeFocus);
      if (ready && focusedSlug() === entry && appState.editingBlockId === null) {
        focusDay(m, resumeFocus);
      }
    });
  }
}

/** Reveal the focused block before a key writes to it (no-op off the stream). */
export function revealFocusedForKey(): void {
  if (streamWanted()) ensureFocusedVisible();
}
