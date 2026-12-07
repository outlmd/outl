import { beforeEach, describe, expect, it, vi } from "vitest";

const core = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => core);

import {
  bgToneColor,
  describeWindow,
  listBgSyncWindows,
  type BgSyncWindow,
} from "./bg-sync-windows";

const STARTED = Date.parse("2026-12-07T09:30:00.123Z");
const NOW = STARTED + 5 * 60 * 1000;

function win(over: Partial<BgSyncWindow> = {}): BgSyncWindow {
  return {
    started_at: "2026-12-07T09:30:00.123Z",
    duration_ms: 3200,
    kind: "refresh",
    outcome: "synced",
    started_transport: true,
    peers_reached: 1,
    ops_received: 12,
    ops_sent: 0,
    ...over,
  };
}

describe("describeWindow", () => {
  it("words a window that synced from a cold launch", () => {
    expect(describeWindow(win(), NOW)).toEqual({
      when: "5 min ago",
      kind: "Refresh",
      outcome: "Synced",
      tone: "ok",
      duration: "3.2 s",
      traffic: "1 peer · ↓12 ↑0",
      coldStart: "started sync",
    });
  });

  it("says nothing about a cold start when the transport was already up", () => {
    expect(
      describeWindow(win({ started_transport: false }), NOW).coldStart,
    ).toBeNull();
  });

  it("pluralises peers, including none", () => {
    expect(describeWindow(win({ peers_reached: 2 }), NOW).traffic).toBe(
      "2 peers · ↓12 ↑0",
    );
    expect(describeWindow(win({ peers_reached: 0 }), NOW).traffic).toBe(
      "0 peers · ↓12 ↑0",
    );
  });

  it("renders unavailable counts as n/a, never as zero", () => {
    const none = describeWindow(
      win({
        outcome: "no_transport",
        started_transport: false,
        peers_reached: null,
        ops_received: null,
        ops_sent: null,
      }),
      NOW,
    );
    expect(none.traffic).toBe("n/a");
    expect(none.traffic).not.toMatch(/0/);

    // One missing figure does not borrow its neighbour's value, and a real
    // zero beside it stays a zero.
    expect(describeWindow(win({ ops_received: null }), NOW).traffic).toBe(
      "1 peer · ↓n/a ↑0",
    );
    expect(describeWindow(win({ ops_sent: null }), NOW).traffic).toBe(
      "1 peer · ↓12 ↑n/a",
    );
    expect(describeWindow(win({ peers_reached: null }), NOW).traffic).toBe(
      "n/a peers · ↓12 ↑0",
    );
  });

  it("calls an expired window warn and says the system ended it", () => {
    const row = describeWindow(
      win({ outcome: "expired", kind: "processing" }),
      NOW,
    );
    expect(row.outcome).toBe("Expired by the system");
    expect(row.kind).toBe("Processing");
    expect(row.tone).toBe("warn");
  });

  it("labels every outcome the backend can send, ok only for the two that did their job", () => {
    const expected: Record<string, [string, "ok" | "warn"]> = {
      synced: ["Synced", "ok"],
      nothing_pending: ["Nothing to sync", "ok"],
      transport_not_ready: ["Transport not ready", "warn"],
      no_transport: ["No transport", "warn"],
      timed_out: ["Timed out", "warn"],
      unreachable: ["No peer reachable", "warn"],
      expired: ["Expired by the system", "warn"],
    };
    for (const [outcome, [label, tone]] of Object.entries(expected)) {
      const row = describeWindow(
        win({ outcome: outcome as BgSyncWindow["outcome"] }),
        NOW,
      );
      expect([outcome, row.outcome, row.tone]).toEqual([outcome, label, tone]);
    }
  });

  it("labels every kind, and falls back to Unknown for one it has never seen", () => {
    const labels = ["refresh", "processing", "flush", "android", "unknown"].map(
      (kind) =>
        describeWindow(win({ kind: kind as BgSyncWindow["kind"] }), NOW).kind,
    );
    expect(labels).toEqual([
      "Refresh",
      "Processing",
      "Flush",
      "Android",
      "Unknown",
    ]);
    expect(
      describeWindow(win({ kind: "bgtask" as BgSyncWindow["kind"] }), NOW).kind,
    ).toBe("Unknown");
  });

  it("shows an outcome it does not know as sent, as a warning", () => {
    const row = describeWindow(
      win({ outcome: "peer_vanished" as BgSyncWindow["outcome"] }),
      NOW,
    );
    expect(row.outcome).toBe("peer_vanished");
    expect(row.tone).toBe("warn");
  });

  it("does not resolve a label through the prototype", () => {
    const row = describeWindow(
      win({
        outcome: "constructor" as BgSyncWindow["outcome"],
        kind: "toString" as BgSyncWindow["kind"],
      }),
      NOW,
    );
    expect(row.outcome).toBe("constructor");
    expect(row.kind).toBe("Unknown");
  });

  it("does not throw on an outcome that is not a string", () => {
    const row = describeWindow(
      win({ outcome: null as unknown as BgSyncWindow["outcome"] }),
      NOW,
    );
    expect(row.outcome).toBe("Unknown");
    expect(row.tone).toBe("warn");
  });

  it("writes milliseconds under a second and seconds from there", () => {
    const dur = (ms: number) =>
      describeWindow(win({ duration_ms: ms }), NOW).duration;
    expect(dur(0)).toBe("0 ms");
    expect(dur(850)).toBe("850 ms");
    expect(dur(999)).toBe("999 ms");
    expect(dur(1000)).toBe("1.0 s");
    expect(dur(3200)).toBe("3.2 s");
    // Half a tenth rounds up, the way a person reading the figure would.
    expect(dur(1049)).toBe("1.0 s");
    expect(dur(1050)).toBe("1.1 s");
    expect(dur(28_450)).toBe("28.5 s");
  });

  it("does not invent a duration it was not given", () => {
    const dur = (ms: number) =>
      describeWindow(win({ duration_ms: ms }), NOW).duration;
    expect(dur(Number.NaN)).toBe("n/a");
    expect(dur(-5)).toBe("n/a");
    expect(dur(undefined as unknown as number)).toBe("n/a");
  });

  it("says unknown time for a start it cannot parse, and for the epoch", () => {
    expect(() =>
      describeWindow(win({ started_at: "not a date" }), NOW),
    ).not.toThrow();
    expect(describeWindow(win({ started_at: "not a date" }), NOW).when).toBe(
      "unknown time",
    );
    expect(describeWindow(win({ started_at: "" }), NOW).when).toBe(
      "unknown time",
    );
    expect(
      describeWindow(win({ started_at: undefined as unknown as string }), NOW)
        .when,
    ).toBe("unknown time");
    expect(
      describeWindow(win({ started_at: "1970-01-01T00:00:00Z" }), NOW).when,
    ).toBe("unknown time");
  });

  it("reads the time relative to now, and just now for a window that is still fresh", () => {
    expect(describeWindow(win(), STARTED + 10_000).when).toBe("just now");
    expect(describeWindow(win(), STARTED + 3 * 3_600_000).when).toBe("3 h ago");
  });
});

describe("bgToneColor", () => {
  it("uses the tokens the paired-device dot already uses, never a literal", () => {
    expect(bgToneColor("ok")).toBe("var(--color-outl-accent-alt)");
    expect(bgToneColor("warn")).toBe("var(--color-outl-warn)");
  });
});

describe("listBgSyncWindows", () => {
  // A block body on purpose: `mockReset()` returns the mock, and a function
  // returned from a hook is run as its teardown, which calls the mock again
  // after the test with whatever error it was set up to throw.
  beforeEach(() => {
    core.invoke.mockReset();
  });

  it("asks for bg_sync_windows with no arguments and returns the list as it came", async () => {
    const list = [win(), win({ outcome: "expired" })];
    core.invoke.mockResolvedValue(list);
    await expect(listBgSyncWindows()).resolves.toEqual(list);
    expect(core.invoke).toHaveBeenCalledTimes(1);
    expect(core.invoke).toHaveBeenCalledWith("bg_sync_windows");
  });

  it("is empty when there is no host", async () => {
    // What the real `invoke` does in a browser or in Vitest: it reads
    // `window.__TAURI_INTERNALS__` and throws a TypeError.
    core.invoke.mockRejectedValue(new TypeError("undefined is not an object"));
    await expect(listBgSyncWindows()).resolves.toEqual([]);
  });

  it("is empty when the command rejects, as an older backend's would", async () => {
    core.invoke.mockRejectedValue("command bg_sync_windows not found");
    await expect(listBgSyncWindows()).resolves.toEqual([]);
  });

  it("is empty when invoke throws before it returns a promise", async () => {
    core.invoke.mockImplementation(() => {
      throw new Error("bridge gone");
    });
    await expect(listBgSyncWindows()).resolves.toEqual([]);
  });

  it("is empty for a reply that is not a list, and drops entries that are not objects", async () => {
    core.invoke.mockResolvedValue(null);
    await expect(listBgSyncWindows()).resolves.toEqual([]);
    core.invoke.mockResolvedValue({ windows: [] });
    await expect(listBgSyncWindows()).resolves.toEqual([]);
    core.invoke.mockResolvedValue([win(), null, "x", win({ kind: "flush" })]);
    await expect(listBgSyncWindows()).resolves.toEqual([
      win(),
      win({ kind: "flush" }),
    ]);
  });
});
