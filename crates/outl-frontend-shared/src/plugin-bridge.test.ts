import { describe, expect, it } from "vitest";

import {
  acceptBridgeMessage,
  createBridgeRateLimit,
  MAX_BRIDGE_ARGS_BYTES,
  MAX_BRIDGE_MESSAGES_PER_SECOND,
} from "./plugin-bridge";

const frame = {} as Window;
const declared = ["refresh", "add"];

const msg = (data: unknown, source: unknown = frame) => ({ source, data });

describe("acceptBridgeMessage", () => {
  it("accepts a declared command with args", () => {
    const got = acceptBridgeMessage(
      msg({ type: "outl:command", command: "add", args: { n: 1 } }),
      frame,
      declared,
    );
    expect(got).toEqual({ command: "add", args: { n: 1 } });
  });

  it("accepts a declared command without args as an empty object", () => {
    const got = acceptBridgeMessage(
      msg({ type: "outl:command", command: "refresh" }),
      frame,
      declared,
    );
    expect(got).toEqual({ command: "refresh", args: {} });
  });

  it("refuses a message from another window", () => {
    const other = {} as Window;
    const data = { type: "outl:command", command: "refresh" };
    expect(acceptBridgeMessage(msg(data, other), frame, declared)).toBeNull();
    expect(acceptBridgeMessage(msg(data, null), frame, declared)).toBeNull();
  });

  it("refuses everything while the frame is not mounted", () => {
    const data = { type: "outl:command", command: "refresh" };
    expect(acceptBridgeMessage(msg(data, null), null, declared)).toBeNull();
    expect(acceptBridgeMessage(msg(data), undefined, declared)).toBeNull();
  });

  it("refuses a wrong or missing type", () => {
    expect(
      acceptBridgeMessage(msg({ type: "other", command: "refresh" }), frame, declared),
    ).toBeNull();
    expect(acceptBridgeMessage(msg({ command: "refresh" }), frame, declared)).toBeNull();
    expect(acceptBridgeMessage(msg("outl:command"), frame, declared)).toBeNull();
    expect(acceptBridgeMessage(msg(null), frame, declared)).toBeNull();
  });

  it("refuses an undeclared or non-string command", () => {
    expect(
      acceptBridgeMessage(msg({ type: "outl:command", command: "drop" }), frame, declared),
    ).toBeNull();
    expect(
      acceptBridgeMessage(msg({ type: "outl:command", command: 7 }), frame, declared),
    ).toBeNull();
    expect(
      acceptBridgeMessage(msg({ type: "outl:command", command: "refresh" }), frame, []),
    ).toBeNull();
  });

  it("refuses args that are not a plain object", () => {
    for (const args of [null, [1], "x", 3, true]) {
      expect(
        acceptBridgeMessage(msg({ type: "outl:command", command: "add", args }), frame, declared),
      ).toBeNull();
    }
  });

  it("refuses args over 16 KiB and keeps the limit inclusive", () => {
    expect(MAX_BRIDGE_ARGS_BYTES).toBe(16 * 1024);
    const overhead = JSON.stringify({ s: "" }).length;
    const fits = { s: "a".repeat(MAX_BRIDGE_ARGS_BYTES - overhead) };
    const over = { s: "a".repeat(MAX_BRIDGE_ARGS_BYTES - overhead + 1) };
    const wrap = (args: unknown) => msg({ type: "outl:command", command: "add", args });
    expect(acceptBridgeMessage(wrap(fits), frame, declared)).not.toBeNull();
    expect(acceptBridgeMessage(wrap(over), frame, declared)).toBeNull();
  });

  it("counts the limit in UTF-8 bytes, the unit the backend counts", () => {
    // 'é' is one UTF-16 unit and two UTF-8 bytes: 9,000 of them are 9,000
    // units but 18,000 bytes, so the Rust cap would refuse what a length
    // check lets through.
    const wrap = (args: unknown) => msg({ type: "outl:command", command: "add", args });
    expect(acceptBridgeMessage(wrap({ s: "é".repeat(9000) }), frame, declared)).toBeNull();
    const overhead = JSON.stringify({ s: "" }).length;
    const fits = { s: "é".repeat((MAX_BRIDGE_ARGS_BYTES - overhead) / 2) };
    expect(acceptBridgeMessage(wrap(fits), frame, declared)).not.toBeNull();
    expect(
      acceptBridgeMessage(wrap({ s: `${fits.s}a` }), frame, declared),
    ).toBeNull();
  });

  it("refuses args that cannot be serialised", () => {
    const cyclic: Record<string, unknown> = {};
    cyclic.self = cyclic;
    expect(
      acceptBridgeMessage(
        msg({ type: "outl:command", command: "add", args: cyclic }),
        frame,
        declared,
      ),
    ).toBeNull();
  });
});

describe("createBridgeRateLimit", () => {
  const limiter = () => {
    let t = 0;
    const limit = createBridgeRateLimit({ now: () => t });
    return { limit, advance: (ms: number) => (t += ms) };
  };

  it("allows 20 messages in a second and drops the 21st", () => {
    expect(MAX_BRIDGE_MESSAGES_PER_SECOND).toBe(20);
    const { limit } = limiter();
    for (let i = 0; i < 20; i++) expect(limit.allow()).toBe(true);
    expect(limit.allow()).toBe(false);
  });

  it("lets the next one through once the window has slid", () => {
    const { limit, advance } = limiter();
    for (let i = 0; i < 20; i++) limit.allow();
    expect(limit.allow()).toBe(false);
    advance(999);
    expect(limit.allow()).toBe(false);
    advance(1);
    expect(limit.allow()).toBe(true);
  });

  it("does not record a dropped message", () => {
    const { limit, advance } = limiter();
    for (let i = 0; i < 20; i++) limit.allow();
    for (let i = 0; i < 50; i++) {
      advance(10);
      limit.allow();
    }
    // 500 ms of refused calls did not push the oldest accepted ones out later.
    advance(500);
    expect(limit.allow()).toBe(true);
  });

  it("starts over after reset", () => {
    const { limit } = limiter();
    for (let i = 0; i < 20; i++) limit.allow();
    expect(limit.allow()).toBe(false);
    limit.reset();
    expect(limit.allow()).toBe(true);
  });
});
