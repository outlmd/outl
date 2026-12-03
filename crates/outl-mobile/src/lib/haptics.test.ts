import { beforeEach, describe, expect, it, vi } from "vitest";

const plugin = vi.hoisted(() => ({
  impactFeedback: vi.fn(),
  notificationFeedback: vi.fn(),
  selectionFeedback: vi.fn(),
}));
const core = vi.hoisted(() => ({ isTauri: vi.fn() }));

vi.mock("@tauri-apps/plugin-haptics", () => plugin);
vi.mock("@tauri-apps/api/core", () => core);

import { haptic } from "./haptics";

const ok = () => Promise.resolve({ status: "ok", data: null });

beforeEach(() => {
  vi.clearAllMocks();
  core.isTauri.mockReturnValue(true);
  plugin.impactFeedback.mockImplementation(ok);
  plugin.notificationFeedback.mockImplementation(ok);
  plugin.selectionFeedback.mockImplementation(ok);
});

describe("haptic", () => {
  it.each(["light", "medium", "heavy"] as const)(
    "%s is an impact of the same style",
    (style) => {
      haptic(style);
      expect(plugin.impactFeedback).toHaveBeenCalledWith(style);
      expect(plugin.notificationFeedback).not.toHaveBeenCalled();
      expect(plugin.selectionFeedback).not.toHaveBeenCalled();
    },
  );

  it.each(["success", "warning"] as const)(
    "%s is a notification of the same type",
    (style) => {
      haptic(style);
      expect(plugin.notificationFeedback).toHaveBeenCalledWith(style);
      expect(plugin.impactFeedback).not.toHaveBeenCalled();
    },
  );

  it("selection is a selection change", () => {
    haptic("selection");
    expect(plugin.selectionFeedback).toHaveBeenCalledTimes(1);
    expect(plugin.impactFeedback).not.toHaveBeenCalled();
  });

  it("defaults to a light impact", () => {
    haptic();
    expect(plugin.impactFeedback).toHaveBeenCalledWith("light");
  });

  it("is a no-op outside Tauri", () => {
    core.isTauri.mockReturnValue(false);
    haptic("light");
    haptic("success");
    haptic("selection");
    expect(plugin.impactFeedback).not.toHaveBeenCalled();
    expect(plugin.notificationFeedback).not.toHaveBeenCalled();
    expect(plugin.selectionFeedback).not.toHaveBeenCalled();
  });

  it("returns before the bridge answers", () => {
    plugin.impactFeedback.mockImplementation(() => new Promise(() => {}));
    expect(haptic("medium")).toBeUndefined();
  });

  it("swallows a rejected bridge call", async () => {
    const unhandled = vi.fn();
    process.on("unhandledRejection", unhandled);
    plugin.impactFeedback.mockImplementation(() =>
      Promise.reject(new Error("plugin haptics not found")),
    );
    haptic("heavy");
    await new Promise((r) => setTimeout(r, 0));
    process.off("unhandledRejection", unhandled);
    expect(unhandled).not.toHaveBeenCalled();
  });

  it("swallows a synchronous throw from the bridge", () => {
    plugin.selectionFeedback.mockImplementation(() => {
      throw new Error("no __TAURI_INTERNALS__");
    });
    expect(() => haptic("selection")).not.toThrow();
  });
});
