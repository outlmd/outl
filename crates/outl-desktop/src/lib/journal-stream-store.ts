import { createSignal } from "solid-js";

import type { BlockNode, PageMeta, PageView } from "@outl/shared/api/types";

/**
 * The journal stream's own slice, kept out of `store.ts` (at its size
 * ratchet).
 *
 * Three days matter and they are different questions:
 * - `anchorSlug`: the day the stream was entered on (usually today). Back /
 *   forward and the day clock key on it, never on the focused day.
 * - `focusedSlug`: the one editable day (`appState.page`). Keys write here.
 * Scrolling never moves focus, and the desktop has no "Back to <day>"
 * door (every day carries its own header), so nothing here tracks which
 * heading is at the top: an observer feeding a signal nobody renders is
 * work for an answer nobody reads.
 */

/** localStorage key: this device's choice, like the property band. Not an `Op`. */
export const STREAM_PREF_KEY = "outl.journal-stream";

type Store = Pick<Storage, "getItem" | "setItem">;

function safeStore(): Store | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

/** On unless this device turned it off. Anything unreadable means on. */
export function readStreamPreference(store: Store | null = safeStore()): boolean {
  try {
    return store?.getItem(STREAM_PREF_KEY) !== "false";
  } catch {
    return true;
  }
}

const [enabled, setEnabledSignal] = createSignal(readStreamPreference());

/** Whether the stream is on. Default `true`; the preference only turns it off. */
export const streamEnabled = enabled;

export function setStreamEnabled(next: boolean, store: Store | null = safeStore()): void {
  setEnabledSignal(next);
  try {
    store?.setItem(STREAM_PREF_KEY, String(next));
  } catch {
    // A full or locked storage costs persistence, never the toggle.
  }
}

const [anchor, setAnchor] = createSignal<string | null>(null);
const [focused, setFocused] = createSignal<string | null>(null);

export const anchorSlug = anchor;
export const focusedSlug = focused;
export const setAnchorSlug = setAnchor;
export const setFocusedSlug = setFocused;

/** What a day that lost focus keeps showing as a preview. */
export interface DaySnapshot {
  page: PageMeta;
  outline: BlockNode[];
}

const [snapshots, setSnapshots] = createSignal<ReadonlyMap<string, DaySnapshot>>(new Map());

export const daySnapshots = snapshots;

export function recordSnapshot(slug: string, snapshot: DaySnapshot): void {
  setSnapshots((prev) => new Map(prev).set(slug, snapshot));
}

export function dropSnapshot(slug: string): void {
  setSnapshots((prev) => {
    if (!prev.has(slug)) return prev;
    const next = new Map(prev);
    next.delete(slug);
    return next;
  });
}

let held: PageView | null = null;

/**
 * The real read of the focused day, held back while a block is being edited
 * because the sidecar diverged. Any newer view of the page makes it stale,
 * so `applyPageState` (the one writer of page state) calls
 * [`discardHeldReconcile`]: replaying it later would paint a pre-edit read
 * over the post-edit outline.
 */
export const heldReconcile = (): PageView | null => held;
export function holdReconcile(view: PageView): void {
  held = view;
}
export function discardHeldReconcile(): void {
  held = null;
}

/** Test seam and reanchor: forget every day-scoped fact. */
export function resetStreamSlice(): void {
  held = null;
  setAnchor(null);
  setFocused(null);
  setSnapshots(new Map());
}
