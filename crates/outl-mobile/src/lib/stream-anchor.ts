import { createSignal } from "solid-js";

import type { PageView } from "@outl/shared/api/types";

/**
 * The facts about a mounted journal stream that live outside it.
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

/** The mounted stream's anchor slug, or `null` with no stream on screen. */
export const [streamAnchor, setStreamAnchor] = createSignal<string | null>(null);

/**
 * **The day being read.** The day whose section covers the top of the
 * scroller, or `null` with no stream on screen. The journal header and the
 * week strip name this day, not the open page: the stream draws no heading
 * of its own, so the chrome is the only thing that says which day the
 * reader has scrolled into. Written by the stream alone, cleared on unmount.
 */
export const [streamReading, setStreamReading] = createSignal<string | null>(null);

let revealHook: ((slug: string) => void) | null = null;

/** Register (or, with `null`, clear) the mounted stream's reveal. */
export function setStreamRevealHook(next: ((slug: string) => void) | null): void {
  revealHook = next;
}

/**
 * The user asked for `slug` from the chrome (week strip, Today, ‹ ›).
 *
 * A new day re-anchors the stream on its own. Asking for the day that is
 * already open does not change the page, so nothing would move: with the
 * reader scrolled three days down, tapping today in the strip would do
 * nothing at all. This is the scroll back to it. No-op with no stream.
 */
export function revealStreamDay(slug: string): void {
  revealHook?.(slug);
}

/**
 * An action on the open page is about to run from the chrome (Fold all,
 * the title's properties sheet). The header names the day being read, so
 * with the reader on another day the title would name one day and the
 * action change another, off screen: bring the open day back first.
 * Nothing moves when the reader is already on it.
 */
export function bringBackOpenDay(openSlug: string): void {
  const reading = streamReading();
  if (reading !== null && reading !== openSlug) revealHook?.(openSlug);
}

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
