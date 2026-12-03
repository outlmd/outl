/**
 * The words for a sync pass: who it is with, what phase it is in, how
 * much moved. One owner for both clients, because the desktop's
 * `<SyncProgressView />` and the phone's Devices sheet describe the same
 * `sync-progress` events, and two copies of these sentences had already
 * drifted on the thousands separator.
 */

import type { PeerDto, SyncProgress } from "../api/types";

/** Short, human-glanceable prefix of a long hex node id. */
export function shortNodeId(nodeId: string): string {
  return nodeId.length <= 10 ? nodeId : nodeId.slice(0, 10);
}

/** Friendly name for a peer's short node id, falling back to the short id. */
export function aliasFor(peers: readonly PeerDto[], shortId: string): string {
  const match = peers.find((p) => p.node_id.startsWith(shortId));
  return match?.alias ?? shortNodeId(shortId);
}

/** Bytes to a compact `8.4 MB` / `912 KB` label. */
export function fmtBytes(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)} MB`;
  if (n >= 1_000) return `${Math.round(n / 1_000)} KB`;
  return `${n} B`;
}

/** Integer with thousands separators (locale-aware). */
export function fmtCount(n: number): string {
  return n.toLocaleString();
}

/** One-line human label for a phase. */
export function phaseLabel(p: SyncProgress, peers: readonly PeerDto[]): string {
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
    case "synced":
      return "Synced";
    case "interrupted":
      return `${who} went away, will retry`;
    case "failed":
      return "Sync failed";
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
