/**
 * The popover behind the count: asks once on open, shows a placeholder
 * while it waits, lists page + trail + text, jumps on a row click, and
 * keeps every key to itself.
 */
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Backlink, BlockNode } from "@outl/shared/api/types";

const api = vi.hoisted(() => ({ blockRefBacklinks: vi.fn() }));
vi.mock("@outl/shared/api/block-refs", () => api);
const jump = vi.hoisted(() => ({ openBacklinkContext: vi.fn() }));
vi.mock("../lib/backlink-jump", () => jump);

import { BlockRefCount } from "./BlockRefCount";
import { closeBlockRefs, openBlockId, showBlockRefs } from "../lib/block-refs";
import { appState, setAppState } from "../lib/store";

let dispose: (() => void) | undefined;
const flush = () => new Promise<void>((r) => setTimeout(r, 0));

const node = (id: string, text: string): BlockNode => ({
  id,
  text,
  todo: null,
  tokens: [{ kind: "plain", value: text }] as BlockNode["tokens"],
  collapsed: false,
  properties: [],
  children: [],
});

const link = (id: string, title: string, text: string): Backlink => ({
  block_id: id,
  todo: null,
  ancestors: [{ id: "anc", text: "Parent trail", tokens: [{ kind: "plain", value: "Parent trail" }] }] as never,
  source_page: { id: `pg-${id}`, slug: title.toLowerCase(), title, kind: "page" } as never,
  source_block: node(id, text),
  source_block_path: [],
});

const popover = () => document.querySelector<HTMLElement>("[data-block-refs-popover]");
const rows = () => Array.from(document.querySelectorAll<HTMLElement>("[data-block-ref-row]"));

async function open() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <BlockRefCount blockId="a" />, host);
  host.querySelector<HTMLButtonElement>("[data-block-ref-count]")!.click();
  await flush();
  return host;
}

beforeEach(() => {
  setAppState("blockRefCounts", { a: 2 } as never);
  setAppState("lastError", null);
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  if (openBlockId()) closeBlockRefs(openBlockId()!);
  setAppState("blockRefCounts", {} as never);
  document.body.innerHTML = "";
  vi.clearAllMocks();
});

describe("BlockRefsPopover", () => {
  it("shows a placeholder while loading, then the rows, and asks only once", async () => {
    let resolve!: (r: Backlink[]) => void;
    api.blockRefBacklinks.mockReturnValue(new Promise((r) => (resolve = r)));
    await open();
    expect(popover()!.textContent).toContain("Loading references");
    expect(rows()).toHaveLength(0);

    resolve([link("c1", "Alpha", "first citation"), link("c2", "Beta", "second citation")]);
    await flush();
    expect(rows()).toHaveLength(2);
    expect(api.blockRefBacklinks).toHaveBeenCalledTimes(1);
  });

  it("renders page title, crumb trail and block text per row", async () => {
    api.blockRefBacklinks.mockResolvedValue([link("c1", "Alpha", "first citation")]);
    await open();
    const row = rows()[0];
    expect(row.textContent).toContain("Alpha");
    expect(row.textContent).toContain("Parent trail");
    expect(row.textContent).toContain("first citation");
  });

  it("jumps to the citing block on a row click and closes", async () => {
    const l = link("c1", "Alpha", "first citation");
    api.blockRefBacklinks.mockResolvedValue([l]);
    await open();
    rows()[0].click();
    await flush();
    expect(jump.openBacklinkContext).toHaveBeenCalledWith(l);
    expect(popover()).toBeNull();
  });

  it("jumps on Enter from a focused row", async () => {
    const l = link("c1", "Alpha", "first citation");
    api.blockRefBacklinks.mockResolvedValue([l]);
    await open();
    rows()[0].dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await flush();
    expect(jump.openBacklinkContext).toHaveBeenCalledWith(l);
  });

  it("closes on Escape and returns focus to the count, without leaking the key", async () => {
    api.blockRefBacklinks.mockResolvedValue([link("c1", "Alpha", "x")]);
    const host = await open();
    const leaked = vi.fn();
    window.addEventListener("keydown", leaked);
    popover()!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    window.removeEventListener("keydown", leaked);
    await flush();
    expect(popover()).toBeNull();
    expect(leaked).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(host.querySelector("[data-block-ref-count]"));
  });

  it("closes on an outside press", async () => {
    api.blockRefBacklinks.mockResolvedValue([link("c1", "Alpha", "x")]);
    await open();
    document.body.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    await flush();
    expect(popover()).toBeNull();
  });

  it("reports a failed fetch on the status line and shows an empty state", async () => {
    api.blockRefBacklinks.mockRejectedValue(new Error("boom"));
    await open();
    expect(appState.lastError).toBe("boom");
    expect(popover()!.textContent).toContain("No references found");
  });

  it("does not stay open for a block that left the page", async () => {
    api.blockRefBacklinks.mockResolvedValue([link("c1", "Alpha", "x")]);
    await open();
    setAppState("blockRefCounts", { a: undefined } as never);
    await flush();
    expect(popover()).toBeNull();
    expect(openBlockId()).toBeNull();
    showBlockRefs("a");
    expect(openBlockId()).toBe("a");
  });
});
