/**
 * A TODO with children folds and unfolds on a two-finger gesture.
 * The recogniser (`lib/pinch-spread.ts`) is global; here the event is
 * dispatched straight at the wrapper it would resolve to.
 */
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";

import { PINCH_EVENT, type PinchDirection } from "../lib/pinch-spread";
import { BlockRow } from "./BlockRow";

vi.mock("../lib/haptics", () => ({ haptic: vi.fn() }));

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function node(id: string, over: Partial<BlockNode> = {}): BlockNode {
  return {
    id,
    text: id,
    todo: null,
    tokens: [{ kind: "plain", value: id }],
    collapsed: false,
    properties: [],
    children: [],
    ...over,
  } as unknown as BlockNode;
}

function mount(block: BlockNode, selectionMode = false, editingId: string | null = null) {
  const onToggleCollapse = vi.fn();
  const [current, setCurrent] = createSignal(block);
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <BlockRow
        block={current()}
        depth={0}
        editingId={editingId}
        draftText={() => ""}
        onStartEdit={() => {}}
        onDraftChange={() => {}}
        onCommitEdit={() => {}}
        onToggleTodo={() => {}}
        onDelete={() => {}}
        onIndent={() => {}}
        onOutdent={() => {}}
        onCreateAfter={() => {}}
        onContextMenu={() => {}}
        onToggleCollapse={onToggleCollapse}
        selectionMode={selectionMode}
      />
    ),
    host,
  );
  return { host, onToggleCollapse, setBlock: setCurrent };
}

const target = (host: HTMLElement) =>
  host.querySelector<HTMLElement>("[data-pinch-target]");

function fire(el: Element, direction: PinchDirection) {
  el.dispatchEvent(new CustomEvent(PINCH_EVENT, { detail: { direction } }));
}

const kid = () => node("kid");

describe("BlockRow pinch", () => {
  it("spread on a collapsed TODO with children unfolds it once", () => {
    const { host, onToggleCollapse } = mount(
      node("t", { todo: "TODO", collapsed: true, children: [kid()] }),
    );
    fire(target(host)!, "spread");
    expect(onToggleCollapse).toHaveBeenCalledTimes(1);
    expect(onToggleCollapse).toHaveBeenCalledWith("t", false);
  });

  it("pinch on an expanded TODO folds it", () => {
    const { host, onToggleCollapse } = mount(
      node("t", { todo: "TODO", children: [kid()] }),
    );
    fire(target(host)!, "pinch");
    expect(onToggleCollapse).toHaveBeenCalledWith("t", true);
  });

  it("spread on an expanded TODO and pinch on a collapsed one do nothing", () => {
    const open = mount(node("t", { todo: "TODO", children: [kid()] }));
    fire(target(open.host)!, "spread");
    expect(open.onToggleCollapse).not.toHaveBeenCalled();
    dispose?.();
    document.body.innerHTML = "";

    const shut = mount(node("t", { todo: "TODO", collapsed: true, children: [kid()] }));
    fire(target(shut.host)!, "pinch");
    expect(shut.onToggleCollapse).not.toHaveBeenCalled();
  });

  it("a plain block with children is not a target", () => {
    const { host } = mount(node("p", { children: [kid()] }));
    expect(target(host)).toBeNull();
  });

  it("a TODO without children is not a target", () => {
    const { host } = mount(node("t", { todo: "TODO" }));
    expect(target(host)).toBeNull();
  });

  it("selection mode ignores the gesture", () => {
    const { host, onToggleCollapse } = mount(
      node("t", { todo: "TODO", children: [kid()] }),
      true,
    );
    fire(target(host)!, "pinch");
    expect(onToggleCollapse).not.toHaveBeenCalled();
  });

  it("the attribute sits on the wrapper that contains the children", () => {
    const { host } = mount(node("t", { todo: "TODO", children: [kid()] }));
    const el = target(host)!;
    expect(el.textContent).toContain("kid");
    expect(el.parentElement).toBe(host);
  });

  it("a nested TODO with children resolves to the innermost wrapper", () => {
    const inner = node("inner", { todo: "TODO", children: [kid()] });
    const { host } = mount(node("outer", { todo: "TODO", children: [inner] }));
    const all = host.querySelectorAll("[data-pinch-target]");
    expect(all).toHaveLength(2);
    const deep = host.querySelector("[data-pinch-target] [data-pinch-target]")!;
    expect(deep.closest("[data-pinch-target]")).toBe(deep);
  });
  it("ignores the gesture on the row being edited", () => {
    const { host, onToggleCollapse } = mount(
      node("t", { todo: "TODO", collapsed: true, children: [kid()] }),
      false,
      "t",
    );
    fire(target(host)!, "spread");
    expect(onToggleCollapse).not.toHaveBeenCalled();
  });

  it("the target follows the block gaining and losing children", () => {
    const { host, setBlock } = mount(node("t", { todo: "TODO" }));
    expect(target(host)).toBeNull();
    setBlock(node("t", { todo: "TODO", children: [kid()] }));
    expect(target(host)).not.toBeNull();
    setBlock(node("t", { todo: null, children: [kid()] }));
    expect(target(host)).toBeNull();
  });

  // After a spread the fingers sit over the children it revealed, so the
  // pinch back has to fold the parent even though no child is a target.
  it("a pinch over a plain child resolves to the task above it", () => {
    const { host } = mount(node("t", { todo: "TODO", children: [kid()] }));
    const child = host.querySelector('[data-block-id="kid"]')!;
    expect(child.closest("[data-pinch-target]")).toBe(target(host));
  });
});
