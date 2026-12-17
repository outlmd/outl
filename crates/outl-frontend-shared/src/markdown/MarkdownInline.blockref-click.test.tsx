import { render } from "solid-js/web";
import { describe, expect, it, vi } from "vitest";

import type { InlineToken, ResolvedBlock } from "../api/types";
import { MarkdownInline, type EmbedMap } from "./MarkdownInline";

vi.mock("../api/commands", () => ({
  readAssetDataUrl: () => Promise.resolve(""),
}));

const handle = "blk-abc123";
const resolved: ResolvedBlock = {
  handle,
  text: "source text",
  page_slug: "notes",
  block_id: "01BLOCK",
  status: null,
  children: [],
};
const embeds: EmbedMap = { [handle]: resolved };

function mount(
  tokens: InlineToken[],
  props: {
    embeds?: EmbedMap;
    onBlockRefClick?: (h: string, r: ResolvedBlock) => void;
    onRefClick?: (t: string) => void;
    variant?: "inline";
  },
  onParent: () => void,
) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(
    () => (
      <div onClick={onParent}>
        <MarkdownInline tokens={tokens} {...props} />
      </div>
    ),
    host,
  );
  return {
    host,
    dispose: () => {
      dispose();
      host.remove();
    },
  };
}

const cases: Array<[string, "blockref" | "embed", string]> = [
  ["blockref", "blockref", "data-outl-blockref"],
  ["embed", "embed", "data-outl-embed"],
];

describe.each(cases)("MarkdownInline %s click (#562)", (_n, kind, attr) => {
  const tokens: InlineToken[] = [{ kind, value: handle }];

  it("calls the handler with the handle and the resolved block, and stops the click", () => {
    const onBlockRefClick = vi.fn();
    const onRefClick = vi.fn();
    const parent = vi.fn();
    const m = mount(tokens, { embeds, onBlockRefClick, onRefClick, variant: "inline" }, parent);
    m.host.querySelector<HTMLElement>(`[${attr}]`)!.click();
    expect(onBlockRefClick).toHaveBeenCalledWith(handle, resolved);
    expect(onRefClick).not.toHaveBeenCalled();
    expect(parent).not.toHaveBeenCalled();
    m.dispose();
  });

  it("is inert for an orphan handle and lets the click reach the row", () => {
    const onBlockRefClick = vi.fn();
    const parent = vi.fn();
    const m = mount(tokens, { embeds: {}, onBlockRefClick }, parent);
    expect(m.host.querySelector(`[${attr}]`)).toBeNull();
    m.host.querySelector("span")!.click();
    expect(onBlockRefClick).not.toHaveBeenCalled();
    expect(parent).toHaveBeenCalled();
    m.dispose();
  });

  it("without a handler the click bubbles and the token is not a button", () => {
    const parent = vi.fn();
    const m = mount(tokens, { embeds }, parent);
    const el = m.host.querySelector<HTMLElement>(`[${attr}]`)!;
    expect(el.getAttribute("role")).toBeNull();
    el.click();
    expect(parent).toHaveBeenCalled();
    m.dispose();
  });

  it("reaches a ref nested inside bold", () => {
    const onBlockRefClick = vi.fn();
    const m = mount(
      [{ kind: "bold", inner: tokens }],
      { embeds, onBlockRefClick },
      vi.fn(),
    );
    m.host.querySelector<HTMLElement>(`[${attr}]`)!.click();
    expect(onBlockRefClick).toHaveBeenCalledTimes(1);
    m.dispose();
  });
});
