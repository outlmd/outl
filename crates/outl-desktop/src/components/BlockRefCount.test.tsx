/**
 * The count at the end of a row: nothing at zero, a labelled button
 * above it, and a click that opens the popover for exactly that block.
 */
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Backlink, BlockNode } from "@outl/shared/api/types";

const api = vi.hoisted(() => ({
  blockRefBacklinks: vi.fn(),
  blockRefCounts: vi.fn(),
}));
vi.mock("@outl/shared/api/block-refs", () => api);
vi.mock("../lib/backlink-jump", () => ({ openBacklinkContext: vi.fn() }));

import { BlockRefCount } from "./BlockRefCount";
import { BlockRow } from "./BlockRow";
import { makeBlock, makeCb } from "./test-helpers/block-editor";
import { closeBlockRefs, openBlockId } from "../lib/block-refs";
import { setAppState } from "../lib/store";

let dispose: (() => void) | undefined;
const flush = () => new Promise<void>((r) => setTimeout(r, 0));

const link = (id: string): Backlink => ({
  block_id: id,
  todo: null,
  ancestors: [],
  source_page: { id: "p", slug: "p", title: "Page P", kind: "page" } as never,
  source_block: { ...makeBlock(id, "cites"), tokens: [] } as BlockNode,
  source_block_path: [],
});

function mount(ui: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(ui as never, host);
  return host;
}

beforeEach(() => {
  api.blockRefBacklinks.mockResolvedValue([link("c1")]);
  setAppState("blockRefCounts", { a: 3, one: 1 } as never);
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  if (openBlockId()) closeBlockRefs(openBlockId()!);
  setAppState("blockRefCounts", {} as never);
  document.body.innerHTML = "";
  vi.clearAllMocks();
});

describe("BlockRefCount", () => {
  it("shows nothing for a block nobody cites", () => {
    const host = mount(() => <BlockRefCount blockId="none" />);
    expect(host.querySelector("[data-block-ref-count]")).toBeNull();
    expect(host.textContent).toBe("");
  });

  it("names the number in its accessible label", () => {
    const host = mount(() => (
      <>
        <BlockRefCount blockId="a" />
        <BlockRefCount blockId="one" />
      </>
    ));
    const [many, single] = Array.from(host.querySelectorAll("[data-block-ref-count]"));
    expect(many.getAttribute("aria-label")).toBe("Referenced by 3 blocks");
    expect(many.textContent).toBe("3");
    expect(single.getAttribute("aria-label")).toBe("Referenced by 1 block");
  });

  it("is not row chrome: it stays visible at rest and never shrinks", () => {
    const host = mount(() => <BlockRefCount blockId="a" />);
    expect(host.querySelector(".outl-row-chrome")).toBeNull();
    expect(host.firstElementChild?.className).toContain("shrink-0");
  });

  it("appears when the batched answer lands, with no reload of the row", async () => {
    const host = mount(() => <BlockRefCount blockId="late" />);
    expect(host.querySelector("[data-block-ref-count]")).toBeNull();
    setAppState("blockRefCounts", { late: 2 } as never);
    await flush();
    expect(host.querySelector("[data-block-ref-count]")?.textContent).toBe("2");
  });

  it("opens the popover for its own block on click, and closes on a second click", async () => {
    const host = mount(() => <BlockRefCount blockId="a" />);
    const button = host.querySelector<HTMLButtonElement>("[data-block-ref-count]")!;

    button.click();
    await flush();
    expect(openBlockId()).toBe("a");
    expect(api.blockRefBacklinks).toHaveBeenCalledWith("a");
    expect(host.querySelector("[data-block-refs-popover]")).not.toBeNull();

    button.click();
    await flush();
    expect(host.querySelector("[data-block-refs-popover]")).toBeNull();
  });

  it("sits after the body in a row and a click on it does not select the row", async () => {
    setAppState("selectedBlockId", null);
    const host = mount(() => (
      <BlockRow
        block={makeBlock("a")}
        depth={0}
        editingId={null}
        visualSet={null}
        cb={makeCb()}
      />
    ));
    const row = host.querySelector(".outl-row")!;
    const last = row.lastElementChild!;
    expect(last.querySelector("[data-block-ref-count]")).not.toBeNull();

    host.querySelector<HTMLButtonElement>("[data-block-ref-count]")!.click();
    await flush();
    const { appState } = await import("../lib/store");
    expect(appState.selectedBlockId).toBeNull();
  });
});
