import { describe, expect, it } from "vitest";

import type { ActorActivity } from "@outl/shared/api/trust";
import type { PeerDto, PeerStatusDto, SyncProgress } from "@outl/shared/api/types";
import type { SyncFeedEntry } from "@outl/shared/peers";

import {
  contributionShares,
  feedForDisplay,
  formatTotalChanges,
  heroModel,
  isSyncingPhase,
  latestChangeAt,
  latestChangeSubtitle,
  peerDotColor,
  relativeBarPct,
  segmentColors,
  totalOps,
  type HeroInput,
} from "./devices-model";

const NOW = 1_700_000_000_000;
const peers: PeerDto[] = [{ node_id: "abcdef0123456789", alias: "MacBook", added_at: "" }];
const online: PeerStatusDto = {
  node_id: "abcdef0123456789",
  alias: "MacBook",
  online: true,
  rtt_ms: 40,
  pending_ops: 0,
};
const actor = (ops: number, last_at_ms = 0, is_local = false, id = "ACTOR000001"): ActorActivity => ({
  actor: id,
  ops,
  last_at_ms,
  is_local,
});

function hero(over: Partial<HeroInput> = {}) {
  return heroModel({
    current: null,
    statuses: [online],
    peers,
    deviceOnline: true,
    actors: undefined,
    nowMs: NOW,
    ...over,
  });
}

describe("isSyncingPhase", () => {
  it("is true only for phases that mean a pass is moving data", () => {
    const peer = "abcdef01";
    const running: SyncProgress[] = [
      { phase: "snapshot", peer, received: 0, total: 1 },
      { phase: "asset", peer, received: 0, total: 1 },
      { phase: "received-ops", peer, count: 1, nodes: [] },
      { phase: "pushed-ops", peer, count: 1 },
    ];
    for (const p of running) expect(isSyncingPhase(p)).toBe(true);
    for (const p of [
      // Every exchange opens with one, idle passes included.
      { phase: "connecting", peer },
      { phase: "synced", peer },
      { phase: "failed", peer, error: "x" },
      { phase: "interrupted", peer },
    ] as SyncProgress[]) {
      expect(isSyncingPhase(p)).toBe(false);
    }
    expect(isSyncingPhase(null)).toBe(false);
  });
});

describe("heroModel", () => {
  it("stays on reachable through an idle pass that only connects", () => {
    const m = hero({ current: { phase: "connecting", peer: "abcdef01" } });
    expect(m.state).not.toBe("syncing");
    expect(m.spinner).toBe(false);
  });

  it("is checking before the first peerStatus answer", () => {
    const m = hero({ statuses: null });
    expect(m.state).toBe("checking");
    expect(m.title).toBe("Checking for devices…");
    expect(m.tone).toBe("var(--color-outl-fg-dim)");
    expect(m.spinner).toBe(false);
  });

  it("is online when a peer answers", () => {
    const m = hero();
    expect(m.title).toBe("A device is reachable");
    expect(m.tone).toBe("var(--color-outl-accent-alt)");
  });

  it("is offline with no peers, with all peers offline, or with the radio off", () => {
    expect(hero({ statuses: [] }).title).toBe("No device reachable");
    expect(hero({ statuses: [{ ...online, online: false }] }).state).toBe("offline");
    expect(hero({ deviceOnline: false }).state).toBe("offline");
    expect(hero({ statuses: [] }).tone).toBe("var(--color-outl-warn)");
  });

  it("is syncing with a spinner while a pass runs, ahead of reachability", () => {
    const m = hero({
      statuses: [],
      current: { phase: "received-ops", peer: "abcdef01", count: 120, nodes: [] },
    });
    expect(m.state).toBe("syncing");
    expect(m.title).toBe("Syncing…");
    expect(m.spinner).toBe(true);
    expect(m.tone).toBe("var(--color-outl-accent)");
    expect(m.subtitle).toBe("Receiving 120 changes from MacBook");
    expect(m.progress).toBeNull();
  });

  it("shows a real progress bar for snapshot and asset phases", () => {
    const m = hero({
      current: { phase: "snapshot", peer: "abcdef01", received: 2_000_000, total: 8_000_000 },
    });
    expect(m.subtitle).toBe("Downloading snapshot from MacBook");
    expect(m.progress).toEqual({ pct: 25, received: "2.0 MB", total: "8.0 MB" });
  });

  it("caps progress at 100 and reads an unknown total as 0", () => {
    const over = hero({ current: { phase: "asset", peer: "abcdef01", received: 9, total: 3 } });
    expect(over.progress?.pct).toBe(100);
    const none = hero({ current: { phase: "asset", peer: "abcdef01", received: 9, total: 0 } });
    expect(none.progress?.pct).toBe(0);
  });

  it("shows a failure in amber, with the error text", () => {
    const m = hero({ current: { phase: "failed", peer: "abcdef01", error: "no route" } });
    expect(m.state).toBe("online");
    expect(m.subtitle).toBe("no route");
    expect(m.subtitleTone).toBe("warn");
  });

  it("words an interruption as a retry, amber, with no dash", () => {
    const m = hero({ current: { phase: "interrupted", peer: "abcdef01", reason: "closed" } });
    expect(m.subtitle).toBe("MacBook went away, will retry");
    expect(m.subtitleTone).toBe("warn");
    expect(m.subtitle).not.toMatch(/[\u2013\u2014]/);
  });

  it("falls back to the latest change when idle", () => {
    const m = hero({
      actors: [actor(5, NOW - 13 * 60_000), actor(1, NOW - 3_600_000)],
      current: { phase: "synced", peer: "abcdef01" },
    });
    expect(m.subtitle).toBe("Latest change 13 min ago");
    expect(m.subtitleTone).toBe("dim");
  });

  it("omits the subtitle while loading or when no actor has a timestamp", () => {
    expect(hero({ actors: undefined }).subtitle).toBeNull();
    expect(hero({ actors: [actor(3, 0)] }).subtitle).toBeNull();
    expect(hero({ actors: [] }).subtitle).toBeNull();
  });
});

describe("latest change", () => {
  it("picks the newest timestamp", () => {
    expect(latestChangeAt([actor(1, 10), actor(1, 30), actor(1, 20)])).toBe(30);
    expect(latestChangeAt([actor(1, 0)])).toBeNull();
    expect(latestChangeAt(undefined)).toBeNull();
    expect(latestChangeSubtitle(null)).toBeNull();
  });
});

describe("contributionShares", () => {
  it("is proportional to ops", () => {
    expect(contributionShares([actor(75), actor(25)], 2)).toEqual([75, 25]);
  });

  it("gives a tiny actor a minimum width and keeps the sum within 100", () => {
    const shares = contributionShares([actor(9999), actor(1)], 3);
    expect(shares[1]).toBeGreaterThan(2.5);
    expect(shares.reduce((a, b) => a + b, 0)).toBeLessThanOrEqual(100.0001);
  });

  it("is empty for a zero total and gives a zero-op actor no width", () => {
    expect(contributionShares([actor(0), actor(0)], 2)).toEqual([]);
    expect(contributionShares(undefined, 2)).toEqual([]);
    expect(contributionShares([actor(10), actor(0)], 2)).toEqual([100, 0]);
  });
});

describe("relativeBarPct", () => {
  it("scales to the busiest actor with a floor", () => {
    expect(relativeBarPct(50, 100, 3)).toBe(50);
    expect(relativeBarPct(1, 1000, 3)).toBe(3);
    expect(relativeBarPct(5, 0, 3)).toBe(0);
    expect(relativeBarPct(0, 10, 3)).toBe(0);
  });
});

describe("segment colours", () => {
  it("paints the local actor in the foreground and cycles the others", () => {
    const colors = segmentColors([
      actor(1, 0, false),
      actor(1, 0, true),
      actor(1, 0, false),
      actor(1, 0, false),
      actor(1, 0, false),
    ]);
    expect(colors[1]).toBe("var(--color-outl-fg)");
    expect(colors[0]).toBe("var(--color-outl-accent)");
    expect(colors[2]).toBe("var(--color-outl-accent-soft)");
    expect(colors[3]).toContain("color-mix");
    expect(colors[4]).toBe(colors[0]);
    for (const c of colors) expect(c).not.toMatch(/#[0-9a-f]{3,8}/i);
  });
});

describe("totals and the feed", () => {
  it("formats the total", () => {
    expect(formatTotalChanges(8084)).toBe("8,084 changes");
    expect(formatTotalChanges(1)).toBe("1 change");
    expect(formatTotalChanges(0)).toBe("0 changes");
    expect(totalOps([actor(3), actor(4)])).toBe(7);
    expect(totalOps(undefined)).toBe(0);
  });

  it("shows at most five feed rows", () => {
    const feed: SyncFeedEntry[] = Array.from({ length: 24 }, (_, id) => ({
      id,
      event: { phase: "synced", peer: "abcdef01" },
      pages: [],
    }));
    expect(feedForDisplay(feed)).toHaveLength(5);
    expect(feedForDisplay(feed.slice(0, 2))).toHaveLength(2);
    expect(feedForDisplay(feed)[0]!.id).toBe(0);
  });
});

describe("peerDotColor", () => {
  it("maps online, offline and unknown", () => {
    expect(peerDotColor(online)).toBe("var(--color-outl-accent-alt)");
    expect(peerDotColor({ ...online, online: false })).toBe("var(--color-outl-warn)");
    expect(peerDotColor(undefined)).toBe("var(--color-outl-fg-dimmer)");
  });
});
