import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";
import { BlockRow, type BlockCallbacks } from "./BlockRow";
import { makeBlock, makeCb } from "./test-helpers/block-editor";

/**
 * DESIGN.md → "Native feel", applied to a block row at rest.
 *
 * A native text view does not narrate itself: no tooltip telling you
 * what a click does, no grey "Click to add text…" in an empty line, no
 * underline under every link until the pointer asks. These pin what the
 * row must *not* draw, because each one crept back as a single attribute.
 */

vi.mock("@outl/shared/api/commands", () => ({
  openRef: vi.fn(),
  pluginList: vi.fn().mockResolvedValue([]),
  searchEmojis: vi.fn().mockResolvedValue([]),
  searchPages: vi.fn().mockResolvedValue([]),
  searchPersons: vi.fn().mockResolvedValue([]),
  listTemplates: vi.fn().mockResolvedValue([]),
}));
vi.mock("@outl/shared/plugins/transformer-registry", () => ({
  runTransform: vi.fn(),
  transformerFor: vi.fn(() => null),
}));

let dispose: (() => void) | undefined;

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mountView(block: BlockNode, cb: BlockCallbacks = makeCb()): HTMLDivElement {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <BlockRow block={block} depth={0} editingId={"someone-else"} visualSet={null} cb={cb} />
    ),
    host,
  );
  return host;
}

const classes = (el: Element | null | undefined) => (el?.className ?? "").split(/\s+/);

describe("an empty block", () => {
  it("draws no placeholder text", () => {
    const host = mountView(makeBlock("blk-empty", ""));
    expect(host.textContent).not.toMatch(/click to/i);
    expect(host.textContent).not.toMatch(/add text/i);
  });

  it("keeps a line to click into, so the row does not collapse", () => {
    const host = mountView(makeBlock("blk-empty", ""));
    const body = host.querySelector("[data-find-body='blk-empty']");
    // One invisible line box: the row stays as tall as a line of text
    // and a click on it still lands in the body's edit handler.
    const strut = body?.querySelector("[data-empty-line]");
    expect(strut).not.toBeNull();
    expect(strut?.getAttribute("aria-hidden")).toBe("true");
  });
});

describe("tooltips on a block row", () => {
  it("leaves the bullet to its accessible name", () => {
    const host = mountView(makeBlock("blk-1"), makeCb({ onFocusBlock: vi.fn() }));
    const bullet = host.querySelector("button[aria-label='Zoom in on block']");
    expect(bullet).not.toBeNull();
    expect(bullet?.hasAttribute("title")).toBe(false);
  });

  it("puts no tooltip on the decorative saved mark", () => {
    const host = mountView(makeBlock("blk-1"));
    const mark = host.querySelector(".outl-saved-mark");
    expect(mark).not.toBeNull();
    expect(mark?.hasAttribute("title")).toBe(false);
  });
});

describe("links in block text", () => {
  const block: BlockNode = {
    ...makeBlock("blk-links", "[[project]] #urgent https://example.com"),
    tokens: [
      { kind: "ref", value: "project" },
      { kind: "plain", value: " " },
      { kind: "tag", value: "#urgent" },
      { kind: "plain", value: " " },
      { kind: "link", value: "https://example.com", href: "https://example.com" },
    ],
  };

  it("colours refs, tags and URLs, and underlines them only on hover", () => {
    const host = mountView(block, makeCb({ onLinkClick: vi.fn() }));
    const ref = host.querySelector("[data-outl-ref='project']");
    const tag = host.querySelector("[data-outl-tag='#urgent']");
    const url = host.querySelector("[data-outl-link='https://example.com']");
    for (const el of [ref, tag, url]) {
      expect(el).not.toBeNull();
      expect(classes(el)).not.toContain("underline");
      expect(classes(el)).toContain("hover:underline");
      expect(classes(el).some((c) => c.startsWith("text-(--color-outl-"))).toBe(true);
    }
  });

  it("does not repeat the URL as a tooltip", () => {
    const host = mountView(block, makeCb({ onLinkClick: vi.fn() }));
    const url = host.querySelector("[data-outl-link='https://example.com']");
    expect(url?.hasAttribute("title")).toBe(false);
  });

  it("follows a ref on click without opening the editor, and edits on other text", () => {
    const cb = makeCb({ onLinkClick: vi.fn() });
    const host = mountView(block, cb);
    host.querySelector<HTMLElement>("[data-outl-ref='project']")!.click();
    expect(cb.onRefClick).toHaveBeenCalledWith("project");
    expect(cb.onStartEdit).not.toHaveBeenCalled();
    host.querySelector<HTMLElement>("[data-find-body='blk-links']")!.click();
    expect(cb.onStartEdit).toHaveBeenCalledWith("blk-links");
  });
});
