import { describe, expect, it, vi } from "vitest";

import type { PageView } from "@outl/shared/api/types";

import { applyPluginReply } from "./plugin-reply";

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
