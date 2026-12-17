/**
 * The count at the end of a cited block: drawn only above zero, a tap
 * opens the sheet and is not the row's own, and a range selection keeps
 * the tap for itself.
 */

import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";

import { BlockBody } from "./BlockBody";

vi.mock("../lib/haptics", () => ({ haptic: vi.fn() }));

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

const block: BlockNode = {
  id: "b1",
  text: "cited",
  todo: null,
  tokens: [{ kind: "plain", value: "cited" }],
  collapsed: false,
  properties: [],
  children: [],
};

function mount(over: { refCount?: number; selectionMode?: boolean } = {}) {
  const onOpenRefs = vi.fn();
  const onStartEdit = vi.fn();
  const onSelectTap = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <BlockBody
        block={block}
        editing={false}
        draftText={() => ""}
        depth={0}
        hasChildren={false}
        onToggleCollapse={() => {}}
        onStartEdit={onStartEdit}
        onDraftChange={() => {}}
        onCommitEdit={() => {}}
        onToggleTodo={() => {}}
        onLongPress={() => {}}
        onOpenRefs={onOpenRefs}
        onSelectTap={onSelectTap}
        {...over}
      />
    ),
    host,
  );
  return { host, onOpenRefs, onStartEdit, onSelectTap };
}

const badge = (host: HTMLElement) =>
  host.querySelector<HTMLButtonElement>("[data-block-ref-count]");

describe("BlockBody ref count", () => {
  it("draws nothing for zero or absent", () => {
    expect(badge(mount({ refCount: 0 }).host)).toBeNull();
    document.body.innerHTML = "";
    expect(badge(mount().host)).toBeNull();
  });

  it("shows the count and opens the sheet on a tap, without editing the row", () => {
    const { host, onOpenRefs, onStartEdit } = mount({ refCount: 3 });
    const b = badge(host)!;
    expect(b.textContent).toBe("3");
    b.click();
    expect(onOpenRefs).toHaveBeenCalledTimes(1);
    expect(onStartEdit).not.toHaveBeenCalled();
  });

  it("leaves the tap to the range while selecting", () => {
    const { host, onOpenRefs, onSelectTap } = mount({ refCount: 3, selectionMode: true });
    badge(host)!.click();
    expect(onOpenRefs).not.toHaveBeenCalled();
    expect(onSelectTap).toHaveBeenCalledTimes(1);
  });
});
