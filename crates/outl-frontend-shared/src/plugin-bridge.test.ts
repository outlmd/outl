import { describe, expect, it } from "vitest";

import { acceptBridgeMessage, MAX_BRIDGE_ARGS_BYTES } from "./plugin-bridge";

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
