import { afterEach, describe, expect, it, vi } from "vitest";

import { onPaletteChange, readPaletteVars } from "./palette-vars";

const root = () => document.documentElement;

afterEach(() => {
  root().removeAttribute("style");
});

describe("palette vars", () => {
  it("reads --color-outl-* tokens by palette field name", () => {
    root().style.setProperty("--color-outl-fg", " white ");
    root().style.setProperty("--color-outl-graph-page-fg", "teal");
    const vars = readPaletteVars(["fg", "graph_page_fg", "bg_elev"] as const);
    expect(vars).toEqual({ fg: "white", graph_page_fg: "teal", bg_elev: "" });
  });

  it("calls back when <html>'s style changes, and stops after dispose", async () => {
    const cb = vi.fn();
    const dispose = onPaletteChange(cb);
    root().style.setProperty("--color-outl-fg", "red");
    await new Promise((r) => setTimeout(r, 0));
    expect(cb).toHaveBeenCalledTimes(1);

    dispose();
    root().style.setProperty("--color-outl-fg", "blue");
    await new Promise((r) => setTimeout(r, 0));
    expect(cb).toHaveBeenCalledTimes(1);
  });

  it("ignores attribute changes other than style", async () => {
    const cb = vi.fn();
    const dispose = onPaletteChange(cb);
    root().setAttribute("data-something", "x");
    await new Promise((r) => setTimeout(r, 0));
    expect(cb).not.toHaveBeenCalled();
    dispose();
    root().removeAttribute("data-something");
  });
});
