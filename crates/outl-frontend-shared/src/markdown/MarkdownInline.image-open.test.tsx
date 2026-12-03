import { render } from "solid-js/web";
import { describe, expect, it, vi } from "vitest";

import type { InlineToken } from "../api/types";
import { MarkdownInline } from "./MarkdownInline";

// Local assets resolve to a `data:` URL through this command; mock it so
// the test never reaches a Tauri backend.
vi.mock("../api/commands", () => ({
  readAssetDataUrl: () => Promise.resolve("data:image/png;base64,QUJD"),
}));

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

function mount(
  tokens: InlineToken[],
  onImageOpen?: (src: string, alt: string) => void,
) {
  const host = document.createElement("div");
  const parentClicks: string[] = [];
  document.body.appendChild(host);
  const dispose = render(
    // The row is a Solid (delegated) `onClick`, as mobile's `BlockBody` is.
    () => (
      <div onClick={() => parentClicks.push("row")}>
        <MarkdownInline
          tokens={tokens}
          variant="inline"
          blockAssets
          onImageOpen={onImageOpen}
        />
      </div>
    ),
    host,
  );
  return {
    host,
    parentClicks,
    dispose: () => {
      dispose();
      host.remove();
    },
  };
}

const remote: InlineToken[] = [
  { kind: "image", alt: "logo", href: "https://example.com/logo.png" },
];

describe("MarkdownInline — onImageOpen (mobile full-screen viewer)", () => {
  it("hands a tapped remote image's src and alt to onImageOpen, and keeps the tap from the row", () => {
    const opened: [string, string][] = [];
    const m = mount(remote, (src, alt) => opened.push([src, alt]));
    const img = m.host.querySelector("img") as HTMLImageElement;
    img.click();
    expect(opened).toEqual([["https://example.com/logo.png", "logo"]]);
    // The tap opened the viewer; it must not also start an edit.
    expect(m.parentClicks).toEqual([]);
    m.dispose();
  });

  it("hands a local asset's resolved data URL, not its `assets/…` href", async () => {
    const opened: [string, string][] = [];
    const m = mount(
      [{ kind: "image", alt: "diagram", href: "assets/abc.png" }],
      (src, alt) => opened.push([src, alt]),
    );
    await tick();
    (m.host.querySelector("img") as HTMLImageElement).click();
    expect(opened).toEqual([["data:image/png;base64,QUJD", "diagram"]]);
    m.dispose();
  });

  it("reaches an image nested inside bold", () => {
    const opened: string[] = [];
    const m = mount([{ kind: "bold", inner: remote }], (src) =>
      opened.push(src),
    );
    (m.host.querySelector("img") as HTMLImageElement).click();
    expect(opened).toEqual(["https://example.com/logo.png"]);
    m.dispose();
  });

  it("is a named, focusable button that Enter and Space open", () => {
    const opened: string[] = [];
    const m = mount(remote, (src) => opened.push(src));
    const img = m.host.querySelector("img") as HTMLImageElement;
    expect(img.getAttribute("role")).toBe("button");
    expect(img.tabIndex).toBe(0);
    expect(img.getAttribute("aria-label")).toBe("Open image: logo");
    for (const key of ["Enter", " ", "a"]) {
      img.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
    }
    expect(opened).toEqual([
      "https://example.com/logo.png",
      "https://example.com/logo.png",
    ]);
    m.dispose();
  });

  it("leaves the image inert when no handler is passed (desktop unchanged)", () => {
    const m = mount(remote);
    const img = m.host.querySelector("img") as HTMLImageElement;
    img.click();
    // The tap is the row's, exactly as before the prop existed.
    expect(m.parentClicks).toEqual(["row"]);
    expect(img.getAttribute("role")).toBeNull();
    m.dispose();
  });
});
