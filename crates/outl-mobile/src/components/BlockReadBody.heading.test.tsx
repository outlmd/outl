import { render } from "solid-js/web";
import { createStore } from "solid-js/store";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, InlineToken } from "@outl/shared/api/types";

vi.mock("@outl/shared/api/commands", () => ({
  openRef: vi.fn(),
  readAssetDataUrl: vi.fn(),
}));

import { BlockReadBody } from "./BlockReadBody";

const plain = (value: string): InlineToken => ({ kind: "plain", value });

function block(
  text: string,
  tokens: InlineToken[] = [plain(text)],
  extra: Partial<BlockNode> = {},
): BlockNode {
  return {
    id: "b1",
    text,
    todo: null,
    tokens,
    collapsed: false,
    properties: [],
    children: [],
    ...extra,
  };
}

let host: HTMLElement | undefined;
let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  host?.remove();
});

function mount(node: BlockNode) {
  host = document.createElement("div");
  document.body.appendChild(host);
  const onRefClick = vi.fn();
  dispose = render(
    () => <BlockReadBody block={node} onRefClick={onRefClick} />,
    host,
  );
  return { onRefClick };
}

const body = () => host!.querySelector<HTMLElement>("p")!;

describe("BlockReadBody headings", () => {
  it.each([1, 2, 3, 4, 5, 6])("renders level %i without its marker", (level) => {
    mount(block(`${"#".repeat(level)} Title`));
    expect(body().getAttribute("role")).toBe("heading");
    expect(body().getAttribute("aria-level")).toBe(String(level));
    expect(body().textContent).toBe("Title");
    expect(body().className).toContain("leading-tight");
    expect(body().className).not.toContain("outl-block-leading");
  });

  it.each(["#tag", "####### x", "#"])("does not treat %j as a heading", (text) => {
    mount(block(text, text === "#tag" ? [{ kind: "tag", value: "tag" }] : undefined));
    expect(body().hasAttribute("role")).toBe(false);
    expect(body().hasAttribute("aria-level")).toBe(false);
    // The tag chip draws its own `#`, so it is found by attribute.
    if (text === "#tag") expect(body().querySelector("[data-outl-tag]")).not.toBeNull();
    else expect(body().textContent).toBe(text);
    expect(body().className).toContain("leading-(--outl-block-leading)");
  });

  it("keeps refs and bold, and the ref tap fires", () => {
    const m = mount(
      block("## **big** [[page]]", [
        plain("## "),
        { kind: "bold", inner: [plain("big")] },
        plain(" "),
        { kind: "ref", value: "page" },
      ]),
    );
    expect(body().textContent).not.toContain("#");
    expect(body().textContent).toContain("big");
    body().querySelector<HTMLElement>("[data-outl-ref]")!.click();
    expect(m.onRefClick).toHaveBeenCalledWith("page");
  });

  it("keeps the properties line outside the heading", () => {
    mount(block("# Title", undefined, { properties: [["caption", "Two tools"]] }));
    expect(host!.textContent).toContain("Two tools");
    expect(body().textContent).not.toContain("caption");
  });

  it("composes with a quote", () => {
    mount(block("> # Title"));
    expect(body().getAttribute("aria-level")).toBe("1");
    expect(body().textContent).toBe("Title");
  });

  it("treats a bare marker as an empty block", () => {
    mount(block("# "));
    expect(body().textContent).toBe("Empty block");
  });

  it("gives a DONE heading the dimmer colour only", () => {
    mount(block("###### Title", undefined, { todo: "DONE" }));
    expect(body().className).toContain("text-(--color-outl-fg-dimmer)");
    expect(body().className.split(/\s+/)).not.toContain("text-(--color-outl-fg-dim)");
  });

  it("follows a change to the mounted block's text", () => {
    const [node, setNode] = createStore(block("plain"));
    mount(node);
    setNode({ text: "### Title", tokens: [plain("### Title")] });
    expect(body().getAttribute("aria-level")).toBe("3");
    expect(body().textContent).toBe("Title");
  });
});
