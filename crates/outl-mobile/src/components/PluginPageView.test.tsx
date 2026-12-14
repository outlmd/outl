/**
 * A plugin page view is untrusted script on a page the user works in, so
 * what is pinned here is the isolation (sandbox, srcdoc), the escape hatch
 * (the outline is one click away) and the gate every message goes through.
 */

import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { PluginPageViewDto } from "@outl/shared/api/plugins";
import { PAGE_VIEW_CSP_META } from "@outl/shared/plugins/page-view-csp";

const pluginPageView = vi.fn();
const pluginPageCommand = vi.fn();

vi.mock("@outl/shared/api/commands-plugins", () => ({
  pluginPageView: (...a: unknown[]) => pluginPageView(...a),
  pluginPageCommand: (...a: unknown[]) => pluginPageCommand(...a),
}));

import { PluginPageView } from "./PluginPageView";
import type { PageMeta } from "@outl/shared/api/types";

const rich = (over: Partial<PluginPageViewDto> = {}): PluginPageViewDto => ({
  plugin_id: "app.outl.demo",
  page_type: "project",
  kind: "rich",
  html: "<p>board</p>",
  commands: ["refresh"],
  ...over,
});

const reply = (view: PluginPageViewDto | null) => ({
  run: { applied: 0, notifications: [], errors: [], views: [] },
  view,
});

let dispose: (() => void) | undefined;

beforeEach(() => {
  pluginPageView.mockReset();
  pluginPageCommand.mockReset();
  sink.message.mockReset();
  sink.views.mockReset();
  sink.view.mockReset();
  vi.spyOn(console, "debug").mockImplementation(() => {});
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

const flush = () => new Promise((r) => setTimeout(r, 0));

const sink = {
  message: vi.fn(),
  views: vi.fn(),
  view: vi.fn(),
};

async function mount(slug = "alpha", pageType = "project") {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const page = { id: "p1", slug, title: slug, kind: "page", page_type: pageType || null } as PageMeta;
  dispose = render(
    () => (
      <PluginPageView page={page} sink={sink} class="mt-1">
        <div data-testid="outline">outline</div>
      </PluginPageView>
    ),
    host,
  );
  await flush();
}

const frame = () => document.body.querySelector("iframe");
const outline = () => document.body.querySelector("[data-testid='outline']");
const toggle = () => document.body.querySelector("button") as HTMLButtonElement | null;

function post(source: unknown, data: unknown) {
  window.dispatchEvent(new MessageEvent("message", { source: source as MessageEventSource, data }));
  return flush();
}

describe("PluginPageView", () => {
  it("shows the outline, and no toggle, when no plugin draws the page", async () => {
    pluginPageView.mockResolvedValue(null);
    await mount();
    expect(outline()).not.toBeNull();
    expect(frame()).toBeNull();
    expect(toggle()).toBeNull();
  });

  it("keeps the outline up while the host has not answered", async () => {
    pluginPageView.mockReturnValue(new Promise(() => {}));
    await mount();
    expect(outline()).not.toBeNull();
  });

  it("keeps the outline when the host fails", async () => {
    pluginPageView.mockRejectedValue(new Error("no host"));
    await mount();
    expect(outline()).not.toBeNull();
  });

  it("asks nothing for a page without a type", async () => {
    await mount("alpha", "");
    expect(pluginPageView).not.toHaveBeenCalled();
    expect(outline()).not.toBeNull();
  });

  it("draws a rich view in a sandboxed srcdoc iframe", async () => {
    pluginPageView.mockResolvedValue(rich());
    await mount();
    const f = frame();
    expect(f).not.toBeNull();
    expect(f?.getAttribute("sandbox")).toBe("allow-scripts");
    expect(f?.outerHTML).not.toContain("allow-same-origin");
    expect(f?.getAttribute("srcdoc")).toBe(`${PAGE_VIEW_CSP_META}<p>board</p>`);
    expect(f?.hasAttribute("src")).toBe(false);
    expect(f?.style.pointerEvents).not.toBe("none");
    expect(outline()).toBeNull();
  });

  it("starts the srcdoc with the CSP meta, after <head> when the plugin has one", async () => {
    pluginPageView.mockResolvedValue(rich());
    await mount();
    expect(frame()?.srcdoc.startsWith(PAGE_VIEW_CSP_META)).toBe(true);
    dispose?.();
    document.body.innerHTML = "";
    pluginPageView.mockResolvedValue(rich({ html: "<head><title>t</title></head><p>x</p>" }));
    await mount();
    expect(frame()?.srcdoc).toBe(`<head>${PAGE_VIEW_CSP_META}<title>t</title></head><p>x</p>`);
  });

  it("drops a flood of declared commands past the rate limit", async () => {
    pluginPageView.mockResolvedValue(rich());
    pluginPageCommand.mockResolvedValue(reply(rich()));
    await mount();
    const win = frame()!.contentWindow;
    for (let i = 0; i < 30; i++) {
      window.dispatchEvent(
        new MessageEvent("message", {
          source: win as MessageEventSource,
          data: { type: "outl:command", command: "refresh" },
        }),
      );
    }
    await flush();
    expect(pluginPageCommand).toHaveBeenCalledTimes(20);
  });

  it("draws a text view read-only, without a frame", async () => {
    pluginPageView.mockResolvedValue(rich({ kind: "text", html: undefined, content: "3 open" }));
    await mount();
    expect(frame()).toBeNull();
    expect(document.body.querySelector("pre")?.textContent).toBe("3 open");
  });

  it("toggles between the view and the outline", async () => {
    pluginPageView.mockResolvedValue(rich());
    await mount();
    expect(toggle()?.textContent).toBe("Show outline");
    toggle()!.click();
    await flush();
    expect(frame()).toBeNull();
    expect(outline()).not.toBeNull();
    expect(toggle()?.textContent).toBe("Show view");
    toggle()!.click();
    await flush();
    expect(frame()).not.toBeNull();
  });

  it("drops a message from another window", async () => {
    pluginPageView.mockResolvedValue(rich());
    await mount();
    await post(window, { type: "outl:command", command: "refresh" });
    expect(pluginPageCommand).not.toHaveBeenCalled();
  });

  it("drops a command the plugin did not declare", async () => {
    pluginPageView.mockResolvedValue(rich());
    await mount();
    await post(frame()!.contentWindow, { type: "outl:command", command: "wipe" });
    expect(pluginPageCommand).not.toHaveBeenCalled();
  });

  it("runs a declared command and re-renders with the returned view", async () => {
    pluginPageView.mockResolvedValue(rich());
    pluginPageCommand.mockResolvedValue(reply(rich({ html: "<p>updated</p>" })));
    await mount();
    await post(frame()!.contentWindow, {
      type: "outl:command",
      command: "refresh",
      args: { n: 2 },
    });
    expect(pluginPageCommand).toHaveBeenCalledWith(
      "app.outl.demo",
      "alpha",
      "refresh",
      JSON.stringify({ n: 2 }),
    );
    expect(frame()?.getAttribute("srcdoc")).toBe(`${PAGE_VIEW_CSP_META}<p>updated</p>`);
  });

  it("hands the run outcome to the sink", async () => {
    pluginPageView.mockResolvedValue(rich());
    pluginPageCommand.mockResolvedValue({
      run: { applied: 1, notifications: ["done"], errors: [], views: [] },
      view: rich(),
    });
    await mount();
    await post(frame()!.contentWindow, { type: "outl:command", command: "refresh" });
    expect(sink.message).toHaveBeenCalledWith("done");
  });

  it("keeps a 44pt toggle", async () => {
    pluginPageView.mockResolvedValue(rich());
    await mount();
    expect(toggle()?.className).toContain("min-h-11");
  });

  it("falls back to the outline when the command leaves no view", async () => {
    pluginPageView.mockResolvedValue(rich());
    pluginPageCommand.mockResolvedValue(reply(null));
    await mount();
    await post(frame()!.contentWindow, { type: "outl:command", command: "refresh" });
    expect(frame()).toBeNull();
    expect(outline()).not.toBeNull();
  });
});
