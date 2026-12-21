import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const core = vi.hoisted(() => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/core", () => core);

import { installPluginForeground } from "./plugin-foreground";

function setVisibility(state: "visible" | "hidden") {
  Object.defineProperty(document, "visibilityState", {
    configurable: true,
    get: () => state,
  });
}

describe("installPluginForeground", () => {
  let uninstall: () => void;

  beforeEach(() => {
    core.invoke.mockClear();
    setVisibility("visible");
  });
  afterEach(() => uninstall());

  it("reports the current state once at install", () => {
    setVisibility("hidden");
    uninstall = installPluginForeground();

    expect(core.invoke).toHaveBeenCalledTimes(1);
    expect(core.invoke).toHaveBeenCalledWith("plugin_set_foreground", { active: false });
  });

  it("follows visibilitychange both ways", () => {
    uninstall = installPluginForeground();
    core.invoke.mockClear();

    setVisibility("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    setVisibility("visible");
    document.dispatchEvent(new Event("visibilitychange"));

    expect(core.invoke.mock.calls).toEqual([
      ["plugin_set_foreground", { active: false }],
      ["plugin_set_foreground", { active: true }],
    ]);
  });

  it("stops reporting after the uninstall", () => {
    uninstall = installPluginForeground();
    uninstall();
    core.invoke.mockClear();

    document.dispatchEvent(new Event("visibilitychange"));

    expect(core.invoke).not.toHaveBeenCalled();
  });

  it("swallows a failed call", async () => {
    core.invoke.mockRejectedValueOnce(new Error("no host"));
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});

    uninstall = installPluginForeground();
    await vi.waitFor(() => expect(warn).toHaveBeenCalled());

    warn.mockRestore();
  });
});
