import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";

import { PAGE_VIEW_CSP_META } from "@outl/shared/plugins/page-view-csp";

import { RichFenceFrame } from "./CodeFenceView";
import { PluginEffectLayer } from "./PluginEffectLayer";
import { dismissPluginView, pluginViews, playPluginViews } from "../lib/plugin-views";

let dispose: (() => void) | undefined;
function mount(ui: () => unknown) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(ui as never, host);
}

afterEach(() => {
  dispose?.();
  dispose = undefined;
  for (const v of pluginViews()) dismissPluginView(v.id);
  document.body.innerHTML = "";
});

describe("plugin overlays", () => {
  it("keeps three live overlays after ten renders, oldest evicted", () => {
    mount(() => PluginEffectLayer());
    for (let i = 1; i <= 10; i++) playPluginViews([`<p>v${i}</p>`]);
    const frames = [...document.querySelectorAll("iframe")];
    expect(frames).toHaveLength(3);
    expect(frames.map((f) => f.getAttribute("srcdoc"))).toEqual(
      ["<p>v8</p>", "<p>v9</p>", "<p>v10</p>"].map((h) => PAGE_VIEW_CSP_META + h),
    );
  });

  it("evicts across one batch too", () => {
    playPluginViews(["a", "b", "c", "d", "e"]);
    expect(pluginViews().map((v) => v.html)).toEqual(["c", "d", "e"]);
  });

  it("puts the page-view CSP in front of the overlay html", () => {
    mount(() => PluginEffectLayer());
    playPluginViews(["<script>fetch('https://evil.example')</script>"]);
    const frame = document.querySelector("iframe")!;
    expect(frame.getAttribute("srcdoc")!.startsWith(PAGE_VIEW_CSP_META)).toBe(true);
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
  });
});

describe("rich fence frame", () => {
  it("carries the same CSP", () => {
    mount(() => RichFenceFrame({ html: "<!doctype html><html><head></head><body>x</body></html>" }));
    const srcdoc = document.querySelector("iframe")!.getAttribute("srcdoc")!;
    expect(srcdoc).toContain(PAGE_VIEW_CSP_META);
    expect(srcdoc.indexOf(PAGE_VIEW_CSP_META)).toBeLessThan(srcdoc.indexOf("<body>"));
  });
});
