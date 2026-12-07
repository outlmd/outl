import { createSignal } from "solid-js";

import { safeStore, type PrefStore } from "../local-store";

/**
 * Whether the journal shows the days before the open one, one scroll.
 *
 * **On unless this device turned it off.** The preference exists only to
 * switch the stream off, so anything unreadable means on. It is the one
 * per-device switch for both clients, kept in `localStorage` and not in an
 * `Op` (root `CLAUDE.md` invariant 7: two devices disagreeing about their
 * own scroll behaviour is not a conflict to reconcile).
 */
export const STREAM_PREF_KEY = "outl.journal-stream";

export function readStreamPreference(store: PrefStore | null = safeStore()): boolean {
  try {
    return store?.getItem(STREAM_PREF_KEY) !== "false";
  } catch {
    return true;
  }
}

const [enabled, setEnabledSignal] = createSignal(readStreamPreference());

/** Whether the stream is on. Default `true`. */
export const streamEnabled = enabled;

export function setStreamEnabled(next: boolean, store: PrefStore | null = safeStore()): void {
  setEnabledSignal(next);
  try {
    store?.setItem(STREAM_PREF_KEY, String(next));
  } catch {
    // A full or locked storage costs persistence, never the toggle.
  }
}
