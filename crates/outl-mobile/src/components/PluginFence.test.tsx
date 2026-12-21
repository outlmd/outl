import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { PAGE_VIEW_CSP_META } from "@outl/shared/plugins/page-view-csp";

const registry = vi.hoisted(() => ({ runTransform: vi.fn() }));
vi.mock("@outl/shared/plugins/transformer-registry", () => registry);

import { PluginFence } from "./PluginFence";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
});

describe("PluginFence", () => {
  it("puts the page-view CSP in front of a rich fence's html", async () => {
    registry.runTransform.mockResolvedValue({ kind: "rich", content: "<p>chart</p>" });
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(
      () =>
        PluginFence({
          blockId: "b1",
          transformer: { plugin_id: "acme", lang: "bars", kind: "rich" } as never,
          body: "a: 1",
          fallback: () => null,
        }),
      host,
    );
    await vi.waitFor(() => expect(document.querySelector("iframe")).not.toBeNull());
    const frame = document.querySelector("iframe")!;
    expect(frame.getAttribute("srcdoc")).toBe(PAGE_VIEW_CSP_META + "<p>chart</p>");
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
  });
});
