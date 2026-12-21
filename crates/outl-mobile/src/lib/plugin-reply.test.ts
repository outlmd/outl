import { describe, expect, it, vi } from "vitest";

import type { PageView } from "@outl/shared/api/types";

import { applyPluginReply, guardPluginView, pluginFlight } from "./plugin-reply";

/**
 * Three surfaces run a plugin command on the phone (the sheet, a header
 * button, the `/` menu) and all three must tell the user the same
 * things about the reply. This pins the one place that decides how.
 */
function sink() {
  return { message: vi.fn(), views: vi.fn(), view: vi.fn() };
}

const view = { page: { id: "p", slug: "p" } } as unknown as PageView;

describe("applyPluginReply", () => {
  it("toasts notifications as-is and prefixes errors", () => {
    const s = sink();
    applyPluginReply(
      { applied: 0, notifications: ["saved"], errors: ["boom"], views: [] },
      s,
    );
    expect(s.message.mock.calls).toEqual([["saved"], ["plugin: boom"]]);
  });

  it("paints overlays only when there are some", () => {
    const s = sink();
    applyPluginReply({ applied: 0, notifications: [], errors: [], views: [] }, s);
    expect(s.views).not.toHaveBeenCalled();
    applyPluginReply(
      { applied: 0, notifications: [], errors: [], views: ["<p>hi</p>"] },
      s,
    );
    expect(s.views).toHaveBeenCalledWith(["<p>hi</p>"]);
  });

  it("hands a refreshed view to the caller, and nothing when absent", () => {
    const s = sink();
    applyPluginReply({ applied: 0, notifications: [], errors: [], views: [] }, s);
    expect(s.view).not.toHaveBeenCalled();
    applyPluginReply({ applied: 1, notifications: [], errors: [], views: [], view }, s);
    expect(s.view).toHaveBeenCalledWith(view);
  });
});

describe("guardPluginView", () => {
  function env(open: string | null, editing: boolean) {
    return {
      openPageId: () => open,
      editing: () => editing,
      apply: vi.fn(),
      refused: vi.fn(),
      defer: vi.fn(),
    };
  }

  it("a late reply after navigation is dropped, not deferred", () => {
    const e = env("other", false);
    guardPluginView(e)(view);
    expect(e.apply).not.toHaveBeenCalled();
    expect(e.refused).toHaveBeenCalledWith(view);
    expect(e.defer).not.toHaveBeenCalled();
  });

  it("a late reply while editing is held back and the page catches up after", () => {
    const e = env("p", true);
    guardPluginView(e)(view);
    expect(e.apply).not.toHaveBeenCalled();
    expect(e.defer).toHaveBeenCalledTimes(1);
  });

  it("applies when the page is open and nothing is edited", () => {
    const e = env("p", false);
    guardPluginView(e)(view);
    expect(e.apply).toHaveBeenCalledWith(view);
    expect(e.defer).not.toHaveBeenCalled();
  });
});

describe("pluginFlight", () => {
  it("a double trigger of the same command runs once", async () => {
    let release!: () => void;
    const fn = vi.fn(() => new Promise<void>((r) => (release = r)));
    const first = pluginFlight.run("acme:stats", fn);
    const second = pluginFlight.run("acme:stats", fn);
    expect(pluginFlight.running()).toEqual(["acme:stats"]);
    release();
    await first;
    expect(await second).toBeUndefined();
    expect(fn).toHaveBeenCalledTimes(1);
  });
});
