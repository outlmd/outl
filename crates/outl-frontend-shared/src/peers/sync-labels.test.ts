import { describe, expect, it } from "vitest";

import type { PeerDto } from "../api/types";

import { aliasFor, feedDetail, fmtBytes, phaseLabel } from "./sync-labels";

const peers: PeerDto[] = [{ node_id: "abcdef0123456789", alias: "MacBook", added_at: "" }];

describe("sync labels", () => {
  it("resolves a short id to an alias, else a short id", () => {
    expect(aliasFor(peers, "abcdef01")).toBe("MacBook");
    expect(aliasFor(peers, "0123456789abcdef")).toBe("0123456789");
    expect(aliasFor([], "abc")).toBe("abc");
  });

  it("formats bytes", () => {
    expect(fmtBytes(512)).toBe("512 B");
    expect(fmtBytes(912_000)).toBe("912 KB");
    expect(fmtBytes(8_400_000)).toBe("8.4 MB");
  });

  it("words every phase", () => {
    const peer = "abcdef01";
    expect(phaseLabel({ phase: "connecting", peer }, peers)).toBe("Connecting to MacBook…");
    expect(phaseLabel({ phase: "snapshot", peer, received: 1, total: 2 }, peers)).toBe(
      "Downloading snapshot from MacBook",
    );
    expect(phaseLabel({ phase: "asset", peer, received: 1, total: 2 }, peers)).toBe(
      "Downloading file from MacBook",
    );
    expect(phaseLabel({ phase: "received-ops", peer, count: 1200, nodes: [] }, peers)).toBe(
      `Receiving ${(1200).toLocaleString()} changes from MacBook`,
    );
    expect(phaseLabel({ phase: "pushed-ops", peer, count: 3 }, peers)).toBe(
      "Sending 3 changes to MacBook",
    );
    expect(phaseLabel({ phase: "synced", peer }, peers)).toBe("Synced");
    expect(phaseLabel({ phase: "interrupted", peer, reason: "closed" }, peers)).toBe(
      "MacBook went away, will retry",
    );
    expect(phaseLabel({ phase: "failed", peer, error: "boom" }, peers)).toBe("Sync failed");
  });

  it("gives a feed line its detail", () => {
    const peer = "abcdef01";
    expect(feedDetail({ phase: "received-ops", peer, count: 4, nodes: [] })).toBe("4 ops");
    expect(feedDetail({ phase: "pushed-ops", peer, count: 4 })).toBe("4 ops sent");
    expect(feedDetail({ phase: "synced", peer })).toBe("synced");
    expect(feedDetail({ phase: "failed", peer, error: "boom" })).toBe("boom");
    expect(feedDetail({ phase: "connecting", peer })).toBe("");
  });
});
