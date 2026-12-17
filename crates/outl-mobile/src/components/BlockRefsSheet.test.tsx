/**
 * The sheet behind a block's citation count: it shows what it is handed,
 * groups it by page, and a tap on a row is `onJump`. The load, its race
 * guard and the close-then-jump order are `createBlockRefs`'s, pinned
 * below.
 */

import { render } from "solid-js/web";
import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Backlink } from "@outl/shared/api/types";

import { BlockRefsSheet } from "./BlockRefsSheet";
import { createBlockRefs } from "./Journal.blockRefs";

const commands = vi.hoisted(() => ({
  resolveEmbeds: vi.fn(() => Promise.resolve({})),
  resolvePageEmbeds: vi.fn(() => Promise.resolve({})),
}));
vi.mock("@outl/shared/api/commands", () => commands);
const refs = vi.hoisted(() => ({
  blockRefBacklinks: vi.fn(),
  blockRefCounts: vi.fn(() => Promise.resolve({})),
}));
vi.mock("@outl/shared/api/block-refs", () => refs);

let dispose: (() => void) | undefined;

beforeEach(() => {
  vi.clearAllMocks();
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function link(
  id: string,
  slug: string,
  text: string,
  over: Partial<Backlink> = {},
): Backlink {
  return {
    block_id: id,
    todo: null,
    ancestors: [],
    source_page: { id: `p-${slug}`, slug, title: slug.toUpperCase(), kind: "page" },
    source_block: {
      id,
      text,
      todo: null,
      tokens: [{ kind: "plain", value: text }],
      collapsed: false,
      properties: [],
      children: [],
    },
    source_block_path: [],
    ...over,
  };
}

function mount(links: Backlink[] | null, open = true) {
  const onClose = vi.fn();
  const onJump = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => <BlockRefsSheet open={open} links={links} onClose={onClose} onJump={onJump} />,
    host,
  );
  return { host, onClose, onJump };
}

describe("BlockRefsSheet", () => {
  it("renders nothing while closed", () => {
    const { host } = mount([link("c1", "a", "one")], false);
    expect(host.textContent).toBe("");
  });

  it("shows a placeholder while the list loads", () => {
    const { host } = mount(null);
    expect(host.querySelector("[data-block-refs-loading]")).not.toBeNull();
    expect(host.querySelector("[data-block-refs-row]")).toBeNull();
  });

  it("groups the citing blocks by page, in order of first appearance", () => {
    const { host } = mount([
      link("c1", "alpha", "first"),
      link("c2", "beta", "second"),
      link("c3", "alpha", "third"),
    ]);
    const groups = [...host.querySelectorAll("[data-block-refs-group]")];
    expect(groups.map((g) => g.getAttribute("data-block-refs-group"))).toEqual([
      "alpha",
      "beta",
    ]);
    expect(groups[0].textContent).toContain("ALPHA");
    expect(groups[0].querySelectorAll("[data-block-refs-row]")).toHaveLength(2);
  });

  it("draws the breadcrumb and the citing text", () => {
    const { host } = mount([
      link("c1", "alpha", "cites the block", {
        ancestors: [
          {
            id: "k1",
            text: "Parent section",
            tokens: [{ kind: "plain", value: "Parent section" }],
          } as Backlink["ancestors"][number],
        ],
      }),
    ]);
    expect(host.textContent).toContain("Parent section");
    expect(host.textContent).toContain("cites the block");
  });

  it("jumps with the tapped row's link", () => {
    const rows = [link("c1", "alpha", "first"), link("c2", "beta", "second")];
    const { host, onJump } = mount(rows);
    (host.querySelector('[data-block-refs-row="c2"]') as HTMLElement).click();
    expect(onJump).toHaveBeenCalledTimes(1);
    expect(onJump).toHaveBeenCalledWith(rows[1]);
  });

  it("says so when nothing cites the block any more", () => {
    const { host } = mount([]);
    expect(host.textContent).toContain("Nothing cites this block any more.");
  });
});

describe("createBlockRefs", () => {
  function controller() {
    const jump = vi.fn(() => Promise.resolve());
    const notify = vi.fn();
    let ctl!: ReturnType<typeof createBlockRefs>;
    dispose = createRoot((d) => {
      ctl = createBlockRefs({ jump, notify });
      return d;
    });
    return { ctl, jump, notify };
  }
  const flush = async () => {
    await Promise.resolve();
    await Promise.resolve();
  };

  it("reads nothing until a count is tapped", () => {
    controller();
    expect(refs.blockRefBacklinks).not.toHaveBeenCalled();
  });

  it("opens with a null list, then fills it", async () => {
    const rows = [link("c1", "alpha", "x")];
    refs.blockRefBacklinks.mockResolvedValue(rows);
    const { ctl } = controller();
    ctl.open("blk");
    expect(refs.blockRefBacklinks).toHaveBeenCalledWith("blk");
    expect(ctl.sheetProps.open).toBe(true);
    expect(ctl.sheetProps.links).toBeNull();
    await flush();
    expect(ctl.sheetProps.links).toEqual(rows);
  });

  it("drops a slow reply that lands after the sheet moved on", async () => {
    let landFirst: (r: Backlink[]) => void = () => {};
    refs.blockRefBacklinks
      .mockImplementationOnce(() => new Promise<Backlink[]>((res) => (landFirst = res)))
      .mockResolvedValueOnce([link("c2", "beta", "second")]);
    const { ctl } = controller();
    ctl.open("one");
    ctl.open("two");
    await flush();
    landFirst([link("c1", "alpha", "first")]);
    await flush();
    expect(ctl.sheetProps.links?.map((l) => l.block_id)).toEqual(["c2"]);
  });

  it("closes before it jumps", async () => {
    refs.blockRefBacklinks.mockResolvedValue([]);
    const { ctl, jump } = controller();
    ctl.open("blk");
    const row = link("c1", "alpha", "x");
    ctl.sheetProps.onJump(row);
    expect(ctl.sheetProps.open).toBe(false);
    expect(jump).toHaveBeenCalledWith(row);
  });

  it("closes and says so when the load fails", async () => {
    refs.blockRefBacklinks.mockRejectedValue(new Error("busy"));
    const { ctl, notify } = controller();
    ctl.open("blk");
    await flush();
    expect(ctl.sheetProps.open).toBe(false);
    expect(notify).toHaveBeenCalledTimes(1);
  });
});
