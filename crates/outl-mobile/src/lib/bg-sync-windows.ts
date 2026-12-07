/**
 * The background windows the system granted outl, as plain data.
 *
 * Neither OS lets a backgrounded app keep syncing, so each platform runs
 * one forced pass inside whatever window it hands out
 * (`src-tauri/src/bg_sync.rs`). Settings lists the last few so a user who
 * wonders why a phone was behind on opening can see what the system
 * allowed: how long the window lasted, whether the transport came up, and
 * what moved.
 *
 * No Solid in here. Every rule that decides a word, a tone or a figure is
 * a function a unit test can call, and the section only paints the result.
 */

import { invoke } from "@tauri-apps/api/core";
import { relativeAgo } from "@outl/shared/trust";

export type BgWindowKind =
  "refresh" | "processing" | "flush" | "android" | "unknown";

export type BgWindowOutcome =
  | "synced"
  | "nothing_pending"
  | "transport_not_ready"
  | "no_transport"
  | "timed_out"
  | "unreachable"
  | "expired";

/** One window, key for key as the `bg_sync_windows` command serialises it. */
export interface BgSyncWindow {
  /** UTC ISO-8601. */
  started_at: string;
  duration_ms: number;
  kind: BgWindowKind;
  outcome: BgWindowOutcome;
  /** This window had to start the sync transport itself (a cold launch). */
  started_transport: boolean;
  /** `null` means unavailable (the transport never came up), not zero. */
  peers_reached: number | null;
  ops_received: number | null;
  ops_sent: number | null;
}

/** What a row says about how the window went. */
export type BgTone = "ok" | "warn";

export interface BgWindowRow {
  when: string;
  kind: string;
  outcome: string;
  tone: BgTone;
  duration: string;
  traffic: string;
  /** `null` unless this window started the transport itself. */
  coldStart: string | null;
}

const UNAVAILABLE = "n/a";

const KIND_LABEL: Record<BgWindowKind, string> = {
  refresh: "Refresh",
  processing: "Processing",
  flush: "Flush",
  android: "Android",
  unknown: "Unknown",
};

const OUTCOME_LABEL: Record<BgWindowOutcome, string> = {
  synced: "Synced",
  nothing_pending: "Nothing to sync",
  transport_not_ready: "Transport not ready",
  no_transport: "No transport",
  timed_out: "Timed out",
  unreachable: "No peer reachable",
  expired: "Expired by the system",
};

/** The two outcomes that mean the window did its job. */
const OK_OUTCOMES: ReadonlySet<string> = new Set<BgWindowOutcome>([
  "synced",
  "nothing_pending",
]);

/**
 * Read the recent windows, newest first. Never rejects.
 *
 * A browser, a test and an older backend have no such command, and the
 * list is a diagnostic: a missing one is an empty section, never an error
 * toast and never a reason the settings sheet fails to open.
 */
export async function listBgSyncWindows(): Promise<BgSyncWindow[]> {
  try {
    const reply = await invoke<BgSyncWindow[]>("bg_sync_windows");
    if (!Array.isArray(reply)) return [];
    return reply.filter((w) => typeof w === "object" && w !== null);
  } catch {
    return [];
  }
}

/** "3.2 s", or "850 ms" under a second; "n/a" for a value that is not a duration. */
function formatDuration(ms: number): string {
  if (typeof ms !== "number" || !Number.isFinite(ms) || ms < 0)
    return UNAVAILABLE;
  const whole = Math.round(ms);
  if (whole < 1000) return `${whole} ms`;
  // Round in tenths of a second, as an integer: `(28.45).toFixed(1)` is
  // "28.4" because 28.45 has no exact binary form.
  return `${(Math.round(whole / 100) / 10).toFixed(1)} s`;
}

function count(n: number | null): string {
  return typeof n === "number" && Number.isFinite(n) ? String(n) : UNAVAILABLE;
}

/**
 * "1 peer · ↓12 ↑0". A `null` is "n/a" and never a zero: zero says the
 * pass looked and found nothing, `null` says the transport never came up
 * to look. A window with all three unavailable is one "n/a", because three
 * of them in a row read as a rendering fault.
 */
function formatTraffic(w: BgSyncWindow): string {
  const { peers_reached: peers, ops_received: received, ops_sent: sent } = w;
  if (peers == null && received == null && sent == null) return UNAVAILABLE;
  const peerLabel = peers === 1 ? "1 peer" : `${count(peers ?? null)} peers`;
  return `${peerLabel} · ↓${count(received ?? null)} ↑${count(sent ?? null)}`;
}

function formatWhen(startedAt: string, nowMs: number): string {
  const at = Date.parse(startedAt);
  // `relativeAgo(0)` means "never", which is not what a zero timestamp from
  // a corrupt row would be telling anyone.
  if (!Number.isFinite(at) || at <= 0) return "unknown time";
  return relativeAgo(at, nowMs);
}

/** An outcome this build does not know is shown as the backend spelled it. */
function outcomeLabel(outcome: string): string {
  if (typeof outcome !== "string" || outcome === "") return "Unknown";
  // `hasOwn`, not a bare lookup: a string like "constructor" would resolve
  // through the prototype to a function.
  return Object.hasOwn(OUTCOME_LABEL, outcome)
    ? OUTCOME_LABEL[outcome as BgWindowOutcome]
    : outcome;
}

function kindLabel(kind: string): string {
  return Object.hasOwn(KIND_LABEL, kind)
    ? KIND_LABEL[kind as BgWindowKind]
    : KIND_LABEL.unknown;
}

/** The words for one window, relative to `nowMs`. */
export function describeWindow(w: BgSyncWindow, nowMs: number): BgWindowRow {
  return {
    when: formatWhen(w.started_at, nowMs),
    kind: kindLabel(w.kind),
    outcome: outcomeLabel(w.outcome),
    // Anything this build cannot name is not known to have gone well.
    tone: OK_OUTCOMES.has(w.outcome) ? "ok" : "warn",
    duration: formatDuration(w.duration_ms),
    traffic: formatTraffic(w),
    coldStart: w.started_transport ? "started sync" : null,
  };
}

/**
 * The dot's colour for a tone. The same two tokens the paired-device dot
 * uses for reachable and not, so one fact has one colour; the outcome is
 * also written out beside it, because a colour alone is not a message.
 */
export function bgToneColor(tone: BgTone): string {
  return tone === "ok"
    ? "var(--color-outl-accent-alt)"
    : "var(--color-outl-warn)";
}
