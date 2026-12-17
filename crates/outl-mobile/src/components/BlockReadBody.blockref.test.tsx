import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, ResolvedBlock } from "@outl/shared/api/types";
import { BlockReadBody } from "./BlockReadBody";

const handle = "blk-abc123";
const resolved: ResolvedBlock = {
  handle,
  text: "source",
  page_slug: "notes",
  block_id: "01SRC",
  status: null,
  children: [],
};
const block: BlockNode = {
  id: "b1",
  text: `((${handle}))`,
  todo: null,
  tokens: [{ kind: "blockref", value: handle }],
  collapsed: false,
  properties: [],
  children: [],
};

function mount(opts: { selectionMode?: boolean; resolve?: boolean } = {}) {
  const host = document.createElement("div");
  const row = vi.fn();
  const follow = vi.fn();
  document.body.appendChild(host);
  render(
    () => (
      <div onClick={row}>
        <BlockReadBody
          block={block}
          selectionMode={opts.selectionMode}
          embeds={opts.resolve === false ? {} : { [handle]: resolved }}
          onBlockRefClick={follow}
        />
      </div>
    ),
    host,
  );
  return { host, row, follow };
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("BlockReadBody block ref tap (#562)", () => {
  it("follows the source and does not reach the row", () => {
    const m = mount();
    m.host.querySelector<HTMLElement>("[data-outl-blockref]")!.click();
    expect(m.follow).toHaveBeenCalledWith(handle, resolved);
    expect(m.row).not.toHaveBeenCalled();
  });

  it("in selection mode the tap extends the selection instead", () => {
    const m = mount({ selectionMode: true });
    m.host.querySelector<HTMLElement>("[data-outl-blockref]")!.click();
    expect(m.follow).not.toHaveBeenCalled();
    expect(m.row).toHaveBeenCalled();
  });

  it("an orphan handle is inert", () => {
    const m = mount({ resolve: false });
    expect(m.host.querySelector("[data-outl-blockref]")).toBeNull();
    m.host.querySelector("span")!.click();
    expect(m.follow).not.toHaveBeenCalled();
    expect(m.row).toHaveBeenCalled();
  });
});
