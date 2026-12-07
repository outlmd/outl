/**
 * May a backlinks reply land? The one owner of the answer, for both
 * clients (the desktop's `replyWanted`, the phone's card `reload`).
 *
 * A reply is a snapshot of the world when it was asked for, and by the time
 * it arrives the user may have left the page, asked again, or written.
 * Pure: the caller keeps the counters and acts on the verdict.
 */
export type AskVerdict = "apply" | "drop" | "reask";

export interface BacklinksAsk<K> {
  /** Which page the ask was for. */
  key: K;
  /** The ask's number: each ask takes the next one. */
  seq: number;
  order: string;
}

export interface BacklinksNow<K> {
  /** The page on screen now. */
  key: K;
  /** The number of the latest ask. */
  latestSeq: number;
  order: string;
  /** A write for this page is in flight or queued. */
  writePending: boolean;
}

/**
 * - `drop`: another page, or the direction moved (the toggle that moved it
 *   asks again itself). Nothing to re-ask.
 * - `reask`: right page but behind a newer ask or a write; the rows it
 *   carries may be older than the user's last action.
 * - `apply`: the latest ask, no write in the way (`own` is a write's own
 *   reply, which by definition is not behind that write).
 */
export function askVerdict<K>(
  ask: BacklinksAsk<K>,
  now: BacklinksNow<K>,
  own = false,
  sameKey: (a: K, b: K) => boolean = Object.is,
): AskVerdict {
  if (!sameKey(ask.key, now.key)) return "drop";
  const current = ask.seq === now.latestSeq && (own || !now.writePending);
  if (!current) return "reask";
  return ask.order === now.order ? "apply" : "drop";
}
