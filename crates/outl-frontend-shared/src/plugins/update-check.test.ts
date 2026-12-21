import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ pluginUpdates: vi.fn() }));
vi.mock("../api/commands-plugins", async (orig) => ({
  ...(await orig<typeof import("../api/commands-plugins")>()),
  pluginUpdates: api.pluginUpdates,
}));

import type { RegistryItem } from "../api/plugins";
import {
  installPluginUpdateCheck,
  pluginUpdateCount,
  recheckPluginUpdates,
  syncPluginUpdateCount,
} from "./update-check";

const HOUR = 3_600_000;
const DAY = 24 * HOUR;
const upd = (n: number) => Array.from({ length: n }, (_, i) => ({ id: `p${i}`, name: "P", installed: "1", latest: "2" }));

function setVisibility(state: "visible" | "hidden") {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
}
const flush = () => vi.advanceTimersByTimeAsync(0);

let uninstall: (() => void) | undefined;

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-12-21T10:00:00Z"));
  api.pluginUpdates.mockReset();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  setVisibility("visible");
});
afterEach(() => {
  uninstall?.();
  uninstall = undefined;
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("installPluginUpdateCheck", () => {
  it("checks at once and publishes the count", async () => {
    api.pluginUpdates.mockResolvedValue(upd(2));
    uninstall = installPluginUpdateCheck();
    await flush();
    expect(api.pluginUpdates).toHaveBeenCalledTimes(1);
    expect(pluginUpdateCount()).toBe(2);
  });

  it("asks the backend again only after 24 h, however often it looks", async () => {
    api.pluginUpdates.mockResolvedValue(upd(1));
    uninstall = installPluginUpdateCheck();
    await flush();
    await vi.advanceTimersByTimeAsync(DAY - HOUR);
    document.dispatchEvent(new Event("visibilitychange"));
    expect(api.pluginUpdates).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(HOUR);
    expect(api.pluginUpdates).toHaveBeenCalledTimes(2);
  });

  it("catches up on a return to visible after the laptop slept", async () => {
    api.pluginUpdates.mockResolvedValue(upd(0));
    uninstall = installPluginUpdateCheck();
    await flush();
    vi.setSystemTime(Date.now() + 30 * HOUR);
    document.dispatchEvent(new Event("visibilitychange"));
    await flush();
    expect(api.pluginUpdates).toHaveBeenCalledTimes(2);
  });

  it("does not check on a change to hidden", async () => {
    api.pluginUpdates.mockResolvedValue(upd(0));
    uninstall = installPluginUpdateCheck();
    await flush();
    vi.setSystemTime(Date.now() + 30 * HOUR);
    setVisibility("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    expect(api.pluginUpdates).toHaveBeenCalledTimes(1);
  });

  it("retries a failed check on the next hourly tick, silently", async () => {
    api.pluginUpdates.mockRejectedValueOnce(new Error("offline")).mockResolvedValue(upd(1));
    uninstall = installPluginUpdateCheck();
    await flush();
    expect(pluginUpdateCount()).toBe(0);
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(HOUR - 1000);
    expect(api.pluginUpdates).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1000);
    expect(api.pluginUpdates).toHaveBeenCalledTimes(2);
    expect(pluginUpdateCount()).toBe(1);
  });

  it("keeps the last count when a later check fails", async () => {
    api.pluginUpdates.mockResolvedValueOnce(upd(3)).mockRejectedValue(new Error("offline"));
    uninstall = installPluginUpdateCheck();
    await flush();
    await vi.advanceTimersByTimeAsync(DAY);
    expect(api.pluginUpdates).toHaveBeenCalledTimes(2);
    expect(pluginUpdateCount()).toBe(3);
  });

  it("never runs two checks at once", async () => {
    let resolve!: (v: unknown) => void;
    api.pluginUpdates.mockReturnValue(new Promise((r) => (resolve = r)));
    uninstall = installPluginUpdateCheck();
    await vi.advanceTimersByTimeAsync(HOUR * 3);
    document.dispatchEvent(new Event("visibilitychange"));
    expect(api.pluginUpdates).toHaveBeenCalledTimes(1);
    resolve(upd(1));
    await flush();
    expect(pluginUpdateCount()).toBe(1);
  });

  it("uninstall stops the timer and the listener", async () => {
    api.pluginUpdates.mockResolvedValue(upd(0));
    installPluginUpdateCheck()();
    await vi.advanceTimersByTimeAsync(DAY * 2);
    document.dispatchEvent(new Event("visibilitychange"));
    expect(api.pluginUpdates).toHaveBeenCalledTimes(1);
  });
});

describe("recheckPluginUpdates", () => {
  it("asks again now and drops the old workspace's count", async () => {
    api.pluginUpdates.mockResolvedValueOnce(upd(2)).mockResolvedValue(upd(0));
    uninstall = installPluginUpdateCheck();
    await flush();
    recheckPluginUpdates();
    expect(pluginUpdateCount()).toBe(0);
    await flush();
    expect(api.pluginUpdates).toHaveBeenCalledTimes(2);
  });

  it("ignores a slow answer from the workspace it replaced", async () => {
    const slow: Array<(v: unknown) => void> = [];
    api.pluginUpdates.mockImplementation(() => new Promise((r) => slow.push(r)));
    uninstall = installPluginUpdateCheck();
    await flush();
    recheckPluginUpdates();
    await flush();
    expect(slow).toHaveLength(2);
    slow[1]!(upd(1));
    await flush();
    slow[0]!(upd(5));
    await flush();
    expect(pluginUpdateCount()).toBe(1);
  });
});

describe("syncPluginUpdateCount", () => {
  const row = (over: Partial<RegistryItem>) =>
    ({ installed: true, update: "2", compatible: true, incompatible_reason: null, ...over }) as RegistryItem;

  it("counts rows with an update this outl can run, and beats an older check in flight", async () => {
    let resolve!: (v: unknown) => void;
    api.pluginUpdates.mockReturnValue(new Promise((r) => (resolve = r)));
    uninstall = installPluginUpdateCheck();
    await flush();
    syncPluginUpdateCount([row({}), row({ compatible: false }), row({ update: null }), row({ installed: false })]);
    expect(pluginUpdateCount()).toBe(1);
    resolve(upd(9));
    await flush();
    expect(pluginUpdateCount()).toBe(1);
  });
});
