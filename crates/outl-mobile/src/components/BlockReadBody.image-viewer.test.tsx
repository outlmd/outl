import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";
import { closeImageViewer } from "../lib/image-viewer";
import { BlockReadBody } from "./BlockReadBody";

/**
 * The viewport is locked against pinch (`index.html`), so a tap on a
 * block image is how the user gets to see it large (invariant 10: the
 * people who pinched the journal for a screenshot's detail land here).
 */
const block: BlockNode = {
  id: "b1",
  text: "![chart](https://example.com/chart.png)",
  todo: null,
  tokens: [
    { kind: "image", alt: "chart", href: "https://example.com/chart.png" },
  ],
  collapsed: false,
  properties: [],
  children: [],
};

function mount(selectionMode = false) {
  const host = document.createElement("div");
  const rowClicks: string[] = [];
  document.body.appendChild(host);
  const dispose = render(
    () => (
      <div onClick={() => rowClicks.push("row")}>
        <BlockReadBody block={block} selectionMode={selectionMode} />
      </div>
    ),
    host,
  );
  return { host, rowClicks, dispose };
}

const viewer = () => document.querySelector('[data-testid="image-viewer"]');

afterEach(() => {
  closeImageViewer();
  document.body.innerHTML = "";
});

describe("BlockReadBody — tapping an image", () => {
  it("opens the full-screen viewer instead of starting an edit", () => {
    const m = mount();
    expect(viewer()).toBeNull();
    (m.host.querySelector("img") as HTMLImageElement).click();
    expect(viewer()).not.toBeNull();
    expect(
      viewer()!.querySelector("img")!.getAttribute("src"),
    ).toBe("https://example.com/chart.png");
    expect(m.rowClicks).toEqual([]);
    m.dispose();
  });

  it("closes the viewer from its Close button", () => {
    const m = mount();
    (m.host.querySelector("img") as HTMLImageElement).click();
    (
      document.querySelector('button[aria-label="Close image"]') as HTMLButtonElement
    ).click();
    expect(viewer()).toBeNull();
    m.dispose();
  });

  it("leaves the tap to the row while a range selection is active", () => {
    const m = mount(true);
    (m.host.querySelector("img") as HTMLImageElement).click();
    expect(viewer()).toBeNull();
    expect(m.rowClicks).toEqual(["row"]);
    m.dispose();
  });

  // A background reload (the 3 s peer poll, a plugin reply, a capture
  // drain) swaps in a new outline, and `<For>` remounts every row. The
  // viewer is the user's, not the row's: it survives that.
  it("stays open when the row that opened it unmounts", () => {
    const m = mount();
    (m.host.querySelector("img") as HTMLImageElement).click();
    m.dispose();
    expect(viewer()).not.toBeNull();
    (
      document.querySelector('button[aria-label="Close image"]') as HTMLButtonElement
    ).click();
    expect(viewer()).toBeNull();
  });
});
