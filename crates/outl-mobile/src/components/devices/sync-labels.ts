/**
 * Sentences for the sync-progress feed, as the phone's compact Devices
 * sheet words them.
 *
 * `SyncProgressView` (shared, desktop) keeps these private, and the sheet
 * redesign was told to leave that component alone, so the phone carries
 * its own copy of the four small pure helpers. They are pinned to the
 * same strings by `sync-labels.test.ts`; the one deliberate difference is
 * the interrupted wording, which is built in `devices-model.ts` without a
 * dash. Promote them to `@outl/shared/peers` when the desktop view is next
 * touched, and delete this file.
 */

import type { PeerDto, SyncProgress } from "@outl/shared/api/types";

/** Friendly name for a peer's short node id, falling back to a short id. */
export function aliasFor(peers: readonly PeerDto[], shortId: string): string {
  const match = peers.find((p) => p.node_id.startsWith(shortId));
  return match?.alias ?? (shortId.length <= 10 ? shortId : shortId.slice(0, 10));
}

/** Bytes to a compact `8.4 MB` / `912 KB` label. */
export function fmtBytes(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)} MB`;
  if (n >= 1_000) return `${Math.round(n / 1_000)} KB`;
  return `${n} B`;
}

/** Integer with thousands separators. */
export function fmtCount(n: number): string {
  return n.toLocaleString("en-US");
}

/**
 * One-line label for a phase that is in flight. `synced`, `failed` and
 * `interrupted` are not "in flight" and the hero words them itself, so
 * they return `null` here.
 */
export function phaseLabel(p: SyncProgress, peers: readonly PeerDto[]): string | null {
  const who = aliasFor(peers, p.peer);
  switch (p.phase) {
    case "connecting":
      return `Connecting to ${who}…`;
    case "snapshot":
      return `Downloading snapshot from ${who}`;
    case "asset":
      return `Downloading file from ${who}`;
    case "received-ops":
      return `Receiving ${fmtCount(p.count)} changes from ${who}`;
    case "pushed-ops":
      return `Sending ${fmtCount(p.count)} changes to ${who}`;
    default:
      return null;
  }
}

/** The trailing detail for a feed line that resolved no page names. */
export function feedDetail(event: SyncProgress): string {
  switch (event.phase) {
    case "received-ops":
      return `${fmtCount(event.count)} ops`;
    case "pushed-ops":
      return `${fmtCount(event.count)} ops sent`;
    case "synced":
      return "synced";
    case "failed":
      return event.error;
    default:
      return "";
  }
}
