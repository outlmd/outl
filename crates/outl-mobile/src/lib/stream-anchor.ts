import { createSignal } from "solid-js";

import type { PageView } from "@outl/shared/api/types";

/**
 * The two facts about a mounted journal stream that live outside it.
 *
 * **The anchor.** The day clock must watch the anchor, not the focused day:
 * tapping Thursday's preview and leaving the app for 30 minutes must not
 * throw the stream away to re-anchor on today, which it already starts at.
 *
 * **The way back from a zoom.** Zooming into a block leaves the stream (the
 * zoom is a page of its own), and unzooming mounts a fresh one on whatever
 * day is open. When that day was a preview the user tapped into, the new
 * stream would anchor there and today would no longer be reachable by
 * scrolling. The unmount leaves what the next mount needs to anchor where
 * the reader was.
 */

const [anchor, setAnchor] = createSignal<string | null>(null);

/** The mounted stream's anchor slug, or `null` with no stream on screen. */
export const streamAnchor = anchor;
export const setStreamAnchor = setAnchor;

export interface StreamResume {
  anchor: string;
  focused: string;
  /** The anchor's preview: it is not in any batch, so only the snapshot has it. */
  anchorView: PageView;
}

let resume: StreamResume | null = null;

export function saveStreamResume(next: StreamResume): void {
  resume = next;
}

/**
 * What the next mount may restore: only when it opens on the day the last
 * stream left focused. Every mount consumes it, so a later navigation to
 * that same day cannot resurrect a stale anchor.
 */
export function takeStreamResume(entry: string): StreamResume | null {
  const taken = resume;
  resume = null;
  return taken && taken.focused === entry && taken.anchor !== entry ? taken : null;
}
