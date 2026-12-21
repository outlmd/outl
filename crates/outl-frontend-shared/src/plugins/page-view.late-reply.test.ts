/**
 * A page command's reply lands seconds later. The notifications and errors
 * are the user's to read whatever page is open; only the page view is
 * dropped once the user left.
 */
import { createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";

const pluginPageView = vi.fn();
const pluginPageCommand = vi.fn();
vi.mock("../api/commands-plugins", () => ({
  pluginPageView: (...a: unknown[]) => pluginPageView(...a),
  pluginPageCommand: (...a: unknown[]) => pluginPageCommand(...a),
}));
vi.mock("../plugin-bridge", () => ({
  acceptBridgeMessage: () => ({ command: "refresh", args: {} }),
  createBridgeRateLimit: () => ({ allow: () => true, reset: () => {} }),
}));

import { createPluginPageView } from "./page-view";

const flush = () => new Promise((r) => setTimeout(r, 0));
const dto = (html: string) => ({
  plugin_id: "p",
  page_type: "project",
  kind: "rich",
  html,
  commands: ["refresh"],
});

describe("createPluginPageView late replies", () => {
  it("hands the run to onRun but keeps its own view when the page changed", async () => {
    pluginPageView.mockResolvedValue(dto("<p>a</p>"));
    let release!: (v: unknown) => void;
    pluginPageCommand.mockReturnValue(new Promise((r) => (release = r)));
    const onRun = vi.fn();
    const [slug, setSlug] = createSignal("alpha");
    const ctl = createRoot(() =>
      createPluginPageView({ slug, pageType: () => "project", onRun }),
    );
    await flush();
    window.dispatchEvent(new MessageEvent("message", { data: {} }));
    setSlug("beta");
    await flush();
    release({
      run: { applied: 1, notifications: ["hi"], errors: ["bad"], views: [] },
      view: dto("<p>late</p>"),
    });
    await flush();
    expect(onRun).toHaveBeenCalledTimes(1);
    expect(onRun.mock.calls[0][0].notifications).toEqual(["hi"]);
    expect(ctl.view()?.html).not.toBe("<p>late</p>");
  });
});
