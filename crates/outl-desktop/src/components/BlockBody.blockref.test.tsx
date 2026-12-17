import { render } from "solid-js/web";
import { reconcile } from "solid-js/store";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, ResolvedBlock } from "@outl/shared/api/types";

vi.mock("@outl/shared/api/commands", () => ({
  openRef: vi.fn(),
  readAssetDataUrl: vi.fn(),
}));

import { BlockBody } from "./BlockBody";
import { setAppState } from "../lib/store";
import { makeCb } from "./test-helpers/block-editor";

const handle = "blk-abc123";
const resolved: ResolvedBlock = {
  handle,
  text: "source",
  page_slug: "notes",
  block_id: "01SRC",
  status: null,
  children: [],
};

function block(kind: "blockref" | "embed"): BlockNode {
  return {
    id: "b1",
    text: `((${handle}))`,
    todo: null,
    tokens: [{ kind, value: handle }],
    collapsed: false,
    properties: [],
    children: [],
  };
}

let host: HTMLElement | undefined;
afterEach(() => {
  host?.remove();
  setAppState("embeds", reconcile({}));
});

describe.each([
  ["blockref", "data-outl-blockref"],
  ["embed", "data-outl-embed"],
] as const)("BlockBody %s click (#562)", (kind, attr) => {
  function mount(resolve = true, onBlockRefClick = vi.fn()) {
    setAppState("embeds", reconcile(resolve ? { [handle]: resolved } : {}));
    const onStartEdit = vi.fn();
    const onRefClick = vi.fn();
    host = document.createElement("div");
    document.body.appendChild(host);
    render(
      () => (
        <BlockBody
          block={block(kind)}
          onStartEdit={onStartEdit}
          cb={makeCb({ onBlockRefClick, onRefClick })}
        />
      ),
      host,
    );
    return { onStartEdit, onRefClick, onBlockRefClick };
  }

  it("follows the source and does not start editing", () => {
    const m = mount();
    host!.querySelector<HTMLElement>(`[${attr}]`)!.click();
    expect(m.onBlockRefClick).toHaveBeenCalledWith(handle, resolved);
    expect(m.onStartEdit).not.toHaveBeenCalled();
    expect(m.onRefClick).not.toHaveBeenCalled();
  });

  it("an orphan handle is inert and the click still edits the block", () => {
    const m = mount(false);
    host!.querySelector<HTMLElement>("span")!.click();
    expect(m.onBlockRefClick).not.toHaveBeenCalled();
    expect(m.onStartEdit).toHaveBeenCalled();
  });
});
