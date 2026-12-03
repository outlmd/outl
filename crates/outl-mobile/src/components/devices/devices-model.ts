/**
 * What the Devices sheet shows, as plain data.
 *
 * No Solid and no Tauri in here: every rule that decides a word, a colour
 * token or a width lives in a function a unit test can call, and the
 * components only paint the result. Everything is derived from data the
 * sheet already holds (the `sync-progress` feed, `peerStatus`,
 * `deviceActivity`); nothing here asks the backend for anything.
 */

import type { ActorActivity } from "@outl/shared/api/trust";
import type { PeerDto, PeerStatusDto, SyncProgress } from "@outl/shared/api/types";
import {
  fmtBytes,
  fmtCount,
  phaseLabel,
  syncState,
  syncStateColor,
  syncStateLabel,
  type SyncFeedEntry,
  type SyncState,
} from "@outl/shared/peers";
import { relativeAgo } from "@outl/shared/trust";

/**
 * Phases that mean "a pass is moving data right now".
 *
 * `connecting` is left out on purpose: every exchange opens with one,
 * including the idle pass the journal's 3 s poll starts against a
 * converged peer, so counting it turned the hero (a live region) into
 * "Syncing…" and back every three seconds with nothing to sync.
 */
const SYNCING_PHASES: ReadonlySet<SyncProgress["phase"]> = new Set([
  "snapshot",
  "asset",
  "received-ops",
  "pushed-ops",
]);

/** `synced`, `failed`, `interrupted` and no event at all are not syncing. */
export function isSyncingPhase(p: SyncProgress | null): boolean {
  return p !== null && SYNCING_PHASES.has(p.phase);
}

/**
 * Did this event move data? A pass that only connected and found nothing
 * to send leaves every peer's pending count where it was, so it is not
 * worth the `O(total ops)` census a recount costs.
 */
export function movedData(p: SyncProgress | null): boolean {
  if (!isSyncingPhase(p)) return false;
  return !("count" in p! && p.count === 0);
}

/** Real transfer progress, for the snapshot and asset phases only. */
export interface HeroProgress {
  /** 0 to 100; 0 while the total is unknown. */
  pct: number;
  /** "3.2 MB" */
  received: string;
  /** "8.4 MB" */
  total: string;
}

export interface HeroModel {
  state: SyncState;
  title: string;
  /** A palette token (`var(--color-outl-...)`) for the mark and the tint. */
  tone: string;
  /** Draw a spinner instead of a dot. */
  spinner: boolean;
  /** `null` when there is nothing honest to say. */
  subtitle: string | null;
  /** `warn` paints the subtitle amber (failed, interrupted). */
  subtitleTone: "dim" | "warn";
  progress: HeroProgress | null;
}

export interface HeroInput {
  /** The sync-progress feed's latest event. */
  current: SyncProgress | null;
  /** The last `peerStatus` answer, `null` before the first one. */
  statuses: readonly PeerStatusDto[] | null;
  /** Paired devices, to turn a short node id into an alias. */
  peers: readonly PeerDto[];
  deviceOnline: boolean;
  /** `undefined` while the op-log read is still in flight. */
  actors: readonly ActorActivity[] | undefined;
  nowMs?: number;
}

/** "Sync: a device is reachable" to "A device is reachable". */
function heroTitle(state: SyncState): string {
  const bare = syncStateLabel(state).replace(/^Sync: /, "");
  return bare.charAt(0).toUpperCase() + bare.slice(1);
}

/** The newest `last_at_ms` across actors, or `null` when none has one. */
export function latestChangeAt(actors: readonly ActorActivity[] | undefined): number | null {
  let best = 0;
  for (const a of actors ?? []) best = Math.max(best, a.last_at_ms);
  return best > 0 ? best : null;
}

/** "Latest change 13 min ago", or `null` without a timestamp. */
export function latestChangeSubtitle(atMs: number | null, nowMs?: number): string | null {
  return atMs === null ? null : `Latest change ${relativeAgo(atMs, nowMs)}`;
}

export function heroModel(input: HeroInput): HeroModel {
  const { current } = input;
  const state = syncState({
    syncing: isSyncingPhase(current),
    peers: input.statuses,
    deviceOnline: input.deviceOnline,
  });
  const base = {
    state,
    title: heroTitle(state),
    tone: syncStateColor(state),
    spinner: state === "syncing",
    subtitleTone: "dim" as const,
    progress: null as HeroProgress | null,
  };

  if (current?.phase === "failed") {
    return { ...base, subtitle: current.error, subtitleTone: "warn" };
  }
  if (current?.phase === "interrupted") {
    return { ...base, subtitle: phaseLabel(current, input.peers), subtitleTone: "warn" };
  }
  if (current && isSyncingPhase(current)) {
    const subtitle = phaseLabel(current, input.peers);
    if (current.phase === "snapshot" || current.phase === "asset") {
      const pct =
        current.total > 0 ? Math.min(100, (current.received / current.total) * 100) : 0;
      const progress = {
        pct,
        received: fmtBytes(current.received),
        total: fmtBytes(current.total),
      };
      return { ...base, subtitle, progress };
    }
    return { ...base, subtitle };
  }
  return {
    ...base,
    subtitle: latestChangeSubtitle(latestChangeAt(input.actors), input.nowMs),
  };
}

/**
 * Each actor's width in the stacked bar, in percent, in input order.
 * An actor with any ops gets at least `minPct` so it stays visible, and if
 * that pushes the sum past 100 everything is scaled back. No ops at all
 * gives `[]`: there is nothing to apportion.
 */
export function contributionShares(
  actors: readonly ActorActivity[] | undefined,
  minPct: number,
): number[] {
  const list = actors ?? [];
  const total = list.reduce((sum, a) => sum + a.ops, 0);
  if (total <= 0) return [];
  const boosted = list.map((a) => (a.ops > 0 ? Math.max(minPct, (a.ops / total) * 100) : 0));
  const sum = boosted.reduce((s, n) => s + n, 0);
  return sum > 100 ? boosted.map((n) => (n * 100) / sum) : boosted;
}

/** An actor's bar relative to the busiest one, never thinner than `minPct`. */
export function relativeBarPct(ops: number, max: number, minPct: number): number {
  if (max <= 0 || ops <= 0) return 0;
  return Math.min(100, Math.max(minPct, (ops / max) * 100));
}

const OTHER_SEGMENT_COLORS = [
  "var(--color-outl-accent)",
  "var(--color-outl-accent-soft)",
  "color-mix(in srgb, var(--color-outl-accent) 55%, transparent)",
];

/**
 * One colour per actor: the local one in the foreground colour, the others
 * cycling through accent shades in the order they appear.
 */
export function segmentColors(actors: readonly ActorActivity[] | undefined): string[] {
  let other = 0;
  return (actors ?? []).map((a) =>
    a.is_local
      ? "var(--color-outl-fg)"
      : OTHER_SEGMENT_COLORS[other++ % OTHER_SEGMENT_COLORS.length]!,
  );
}

/** "8,084 changes" / "1 change". */
export function formatTotalChanges(n: number): string {
  return `${fmtCount(n)} ${n === 1 ? "change" : "changes"}`;
}

/** Sum of ops across actors. */
export function totalOps(actors: readonly ActorActivity[] | undefined): number {
  return (actors ?? []).reduce((sum, a) => sum + a.ops, 0);
}

/** How many feed rows the compact list draws; the state keeps more. */
export const FEED_DISPLAY_MAX = 5;

export function feedForDisplay(
  feed: readonly SyncFeedEntry[],
  max: number = FEED_DISPLAY_MAX,
): SyncFeedEntry[] {
  return feed.slice(0, max);
}

/** The dot colour for a paired device, from its latest status. */
export function peerDotColor(status: PeerStatusDto | undefined): string {
  if (!status) return "var(--color-outl-fg-dimmer)";
  return status.online ? "var(--color-outl-accent-alt)" : "var(--color-outl-warn)";
}
