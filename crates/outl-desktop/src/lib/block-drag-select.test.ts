/**
 * Mouse drag over the outline: inside one block it is a text selection,
 * across a block boundary it is a Visual block range. Shift+click
 * extends the range, and a drag never opens the editor.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: vi.fn(() => ({ close: vi.fn() })),
}));

import {
  DRAG_SLOP_PX,
  createBlockDragSelect,
  edgeScrollDelta,
  outlineBlockIdAt,
  shouldStartEdit,
} from "./block-drag-select";
import { appState, setAppState } from "./store";

function block(id: string, children: BlockNode[] = []): BlockNode {
  return {
    id,
    text: id,
    todo: null,
    tokens: [],
    collapsed: false,
    properties: [],
    children,
  };
}

/** Outline rows `a`..`c` plus one backlink row showing block `bl`, which
 *  carries a `data-block-id` of its own (its editor's textarea does). */
function mountDom() {
  document.body.innerHTML = `
    <main data-outl-region="outline">
      <div data-outl-scroller>
        <div data-block-id="a"><div data-body="a">alpha</div></div>
        <div data-block-id="b"><div data-body="b">bravo</div></div>
        <div data-block-id="c"><div data-body="c">charlie</div></div>
        <div data-backlink-row="k1"><div data-block-id="a"><span data-body="bl">backlink</span></div></div>
        <textarea data-block-id="b" data-ta="b"></textarea>
      </div>
    </main>`;
  const root = document.querySelector<HTMLElement>("main")!;
  const scroller = document.querySelector<HTMLElement>("[data-outl-scroller]")!;
  return { root, scroller };
}

function body(id: string): HTMLElement {
  return document.querySelector<HTMLElement>(`[data-body="${id}"]`)!;
}

/** Hit test driven by the test: whatever element `under` points at. */
let under: Element | null = null;

function setup() {
  const { root, scroller } = mountDom();
  const frames: FrameRequestCallback[] = [];
  const ctl = createBlockDragSelect({
    root: () => root,
    scroller: () => scroller,
    hitTest: () => under,
    requestFrame: (cb) => (frames.push(cb), frames.length),
    cancelFrame: () => {},
  });
  return { ctl, root, scroller, frames };
}

function pointer(type: string, init: PointerEventInit & { target?: Element }) {
  const ev = new MouseEvent(type, {
    bubbles: true,
    cancelable: true,
    button: 0,
    ...init,
  }) as unknown as PointerEvent;
  if (init.target) Object.defineProperty(ev, "target", { value: init.target });
  return ev;
}

function down(ctl: ReturnType<typeof setup>["ctl"], el: Element, x = 10, y = 10, shiftKey = false) {
  ctl.onPointerDown(pointer("pointerdown", { target: el, clientX: x, clientY: y, shiftKey }));
}

function move(x: number, y: number, over: Element | null) {
  under = over;
  document.dispatchEvent(pointer("pointermove", { clientX: x, clientY: y }));
}

function up(x: number, y: number) {
  document.dispatchEvent(pointer("pointerup", { clientX: x, clientY: y }));
}

beforeEach(() => {
  under = null;
  setAppState({
    outline: [block("a"), block("b"), block("c")],
    mode: "vim-normal",
    visualAnchorId: null,
    selectedBlockId: null,
    editingBlockId: null,
  });
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("shouldStartEdit", () => {
  it("edits on a plain click", () => {
    expect(
      shouldStartEdit({ selectionCollapsedInBody: true, dragCrossed: false, movedPx: 0 }),
    ).toBe(true);
  });

  it("refuses with text selected, after crossing a row, or past the slop", () => {
    expect(
      shouldStartEdit({ selectionCollapsedInBody: false, dragCrossed: false, movedPx: 0 }),
    ).toBe(false);
    expect(
      shouldStartEdit({ selectionCollapsedInBody: true, dragCrossed: true, movedPx: 0 }),
    ).toBe(false);
    expect(
      shouldStartEdit({
        selectionCollapsedInBody: true,
        dragCrossed: false,
        movedPx: DRAG_SLOP_PX + 1,
      }),
    ).toBe(false);
    expect(
      shouldStartEdit({
        selectionCollapsedInBody: true,
        dragCrossed: false,
        movedPx: DRAG_SLOP_PX,
      }),
    ).toBe(true);
  });
});

describe("outlineBlockIdAt", () => {
  it("answers only for rows of the outline", () => {
    mountDom();
    const ids = ["a", "b", "c"];
    expect(outlineBlockIdAt(body("b"), ids)).toBe("b");
    expect(outlineBlockIdAt(body("bl"), ids)).toBeNull();
    expect(outlineBlockIdAt(null, ids)).toBeNull();
    expect(outlineBlockIdAt(body("b"), ["a"])).toBeNull();
  });
});

describe("edgeScrollDelta", () => {
  it("scrolls inside the 40px bands and nowhere else", () => {
    expect(edgeScrollDelta(300, 0, 600)).toBe(0);
    expect(edgeScrollDelta(5, 0, 600)).toBeLessThan(0);
    expect(edgeScrollDelta(595, 0, 600)).toBeGreaterThan(0);
    expect(Math.abs(edgeScrollDelta(0, 0, 600))).toBeGreaterThan(
      Math.abs(edgeScrollDelta(30, 0, 600)),
    );
  });
});

describe("drag across rows", () => {
  it("turns into a Visual range anchored at the start block", () => {
    const { ctl, root } = setup();
    const clear = vi.spyOn(window.getSelection()!, "removeAllRanges");
    down(ctl, body("a"));
    move(10, 30, body("b"));
    expect(clear).toHaveBeenCalled();
    expect(appState.mode).toBe("vim-visual");
    expect(appState.visualAnchorId).toBe("a");
    expect(appState.selectedBlockId).toBe("b");
    expect(root.hasAttribute("data-block-drag")).toBe(true);

    move(10, 50, body("c"));
    expect(appState.selectedBlockId).toBe("c");

    up(10, 50);
    expect(root.hasAttribute("data-block-drag")).toBe(false);
    expect(ctl.allowEdit()).toBe(false);
    ctl.dispose();
  });

  it("keeps clearing the text selection the engine goes on extending", () => {
    // WebKit started the text selection on mousedown and keeps growing it
    // under the pointer even after `user-select: none` lands mid-gesture,
    // which painted page text across the dragged range in the lab.
    const { ctl } = setup();
    down(ctl, body("a"));
    move(10, 30, body("b"));
    const sel = window.getSelection()!;
    const grow = () => {
      sel.removeAllRanges();
      const r = document.createRange();
      r.selectNodeContents(body("c"));
      sel.addRange(r);
    };
    grow();
    move(10, 50, body("c"));
    expect(sel.rangeCount).toBe(0);
    grow();
    up(10, 50);
    expect(sel.rangeCount).toBe(0);
    ctl.dispose();
  });

  it("back on the start row keeps a one-row range", () => {
    const { ctl } = setup();
    down(ctl, body("a"));
    move(10, 30, body("b"));
    move(10, 10, body("a"));
    expect(appState.mode).toBe("vim-visual");
    expect(appState.visualAnchorId).toBe("a");
    expect(appState.selectedBlockId).toBe("a");
    up(10, 10);
    ctl.dispose();
  });

  it("inside one row stays a text selection", () => {
    const { ctl, root } = setup();
    down(ctl, body("a"));
    move(60, 10, body("a"));
    expect(appState.mode).toBe("vim-normal");
    expect(appState.visualAnchorId).toBeNull();
    expect(root.hasAttribute("data-block-drag")).toBe(false);
    up(60, 10);
    // Moved past the slop: the click that follows must not open the editor.
    expect(ctl.allowEdit()).toBe(false);
    ctl.dispose();
  });

  it("ignores a backlink row under the pointer", () => {
    const { ctl } = setup();
    down(ctl, body("a"));
    move(10, 80, body("bl"));
    expect(appState.mode).toBe("vim-normal");
    expect(appState.visualAnchorId).toBeNull();
    up(10, 80);
    ctl.dispose();
  });

  it("does not start from inside a textarea", () => {
    const { ctl } = setup();
    down(ctl, document.querySelector("[data-ta]")!);
    move(10, 50, body("c"));
    expect(appState.mode).toBe("vim-normal");
    up(10, 50);
    ctl.dispose();
  });

  it("auto-scrolls near the scroller's edge once crossed", () => {
    const { ctl, scroller, frames } = setup();
    vi.spyOn(scroller, "getBoundingClientRect").mockReturnValue({
      top: 0,
      bottom: 600,
      left: 0,
      right: 400,
      width: 400,
      height: 600,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });
    down(ctl, body("a"));
    move(10, 30, body("b"));
    move(10, 595, body("c"));
    const before = scroller.scrollTop;
    let scrolled = 0;
    Object.defineProperty(scroller, "scrollTop", {
      get: () => before + scrolled,
      set: (v: number) => (scrolled = v - before),
      configurable: true,
    });
    frames.splice(0).forEach((f) => f(0));
    expect(scrolled).toBeGreaterThan(0);
    up(10, 595);
    ctl.dispose();
  });
});

describe("plain click", () => {
  it("edits when nothing moved", () => {
    const { ctl } = setup();
    down(ctl, body("a"));
    up(10, 10);
    expect(ctl.allowEdit()).toBe(true);
    ctl.dispose();
  });

  it("outside the Visual range leaves Visual", () => {
    const { ctl } = setup();
    setAppState({ mode: "vim-visual", visualAnchorId: "a", selectedBlockId: "b" });
    down(ctl, body("c"));
    expect(appState.mode).toBe("vim-normal");
    expect(appState.visualAnchorId).toBeNull();
    up(10, 10);
    ctl.dispose();
  });

  it("inside the Visual range keeps it", () => {
    const { ctl } = setup();
    setAppState({ mode: "vim-visual", visualAnchorId: "a", selectedBlockId: "b" });
    down(ctl, body("b"));
    expect(appState.mode).toBe("vim-visual");
    up(10, 10);
    ctl.dispose();
  });

  // The range survives the press so a drag can start from it, but the
  // click that opens an editor must leave Visual: `detectMode` checks
  // Visual before focus, so every key typed would run a range op.
  it("inside the Visual range leaves Visual once the click opens the editor", () => {
    const { ctl } = setup();
    setAppState({ mode: "vim-visual", visualAnchorId: "a", selectedBlockId: "c" });
    down(ctl, body("b"));
    up(10, 10);
    expect(ctl.allowEdit("b")).toBe(true);
    expect(appState.mode).toBe("vim-normal");
    expect(appState.visualAnchorId).toBeNull();
    ctl.dispose();
  });

  it("a refused edit keeps Visual", () => {
    const { ctl } = setup();
    setAppState({ mode: "vim-visual", visualAnchorId: "a", selectedBlockId: "c" });
    down(ctl, body("b"));
    up(30, 30);
    expect(ctl.allowEdit("b")).toBe(false);
    expect(appState.mode).toBe("vim-visual");
    ctl.dispose();
  });
});

describe("leftover text selection", () => {
  function selectText(el: Element) {
    const sel = window.getSelection()!;
    sel.removeAllRanges();
    const range = document.createRange();
    range.selectNodeContents(el);
    sel.addRange(range);
  }

  afterEach(() => window.getSelection()?.removeAllRanges());

  it("in another block does not veto opening this one", () => {
    const { ctl } = setup();
    selectText(body("a"));
    down(ctl, body("c"));
    up(10, 10);
    expect(ctl.allowEdit("c")).toBe(true);
    ctl.dispose();
  });

  it("in the clicked block vetoes the edit", () => {
    const { ctl } = setup();
    selectText(body("c"));
    down(ctl, body("c"));
    up(10, 10);
    expect(ctl.allowEdit("c")).toBe(false);
    ctl.dispose();
  });
});

describe("shift+click", () => {
  function shiftDown(ctl: ReturnType<typeof setup>["ctl"], el: Element) {
    down(ctl, el, 10, 10, true);
    const ev = pointer("mousedown", { target: el, shiftKey: true });
    ctl.onMouseDown(ev as unknown as MouseEvent);
    return ev;
  }

  it("extends from the selected block and does not edit", () => {
    const { ctl } = setup();
    setAppState({ selectedBlockId: "a" });
    const ev = shiftDown(ctl, body("c"));
    expect(ev.defaultPrevented).toBe(true);
    expect(appState.mode).toBe("vim-visual");
    expect(appState.visualAnchorId).toBe("a");
    expect(appState.selectedBlockId).toBe("c");
    up(10, 10);
    expect(ctl.allowEdit()).toBe(false);
    ctl.dispose();
  });

  it("keeps an existing Visual anchor", () => {
    const { ctl } = setup();
    setAppState({ mode: "vim-visual", visualAnchorId: "b", selectedBlockId: "b" });
    shiftDown(ctl, body("a"));
    expect(appState.visualAnchorId).toBe("b");
    expect(appState.selectedBlockId).toBe("a");
    ctl.dispose();
  });

  it("anchors at the block being edited, committing it by blur", () => {
    const { ctl } = setup();
    const ta = document.querySelector<HTMLTextAreaElement>("[data-ta]")!;
    ta.focus();
    const blur = vi.spyOn(ta, "blur");
    setAppState({ editingBlockId: "b", selectedBlockId: "b" });
    shiftDown(ctl, body("c"));
    expect(blur).toHaveBeenCalled();
    expect(appState.visualAnchorId).toBe("b");
    expect(appState.selectedBlockId).toBe("c");
    ctl.dispose();
  });

  it("with no cursor anywhere anchors at the clicked block", () => {
    const { ctl } = setup();
    shiftDown(ctl, body("b"));
    expect(appState.visualAnchorId).toBe("b");
    expect(appState.selectedBlockId).toBe("b");
    ctl.dispose();
  });
});

describe("drag select under the pinned day heading", () => {
  it("edge band starts below the pin and a pointer over it still picks the row below", () => {
    const { ctl, scroller, frames } = setup();
    scroller.style.setProperty("--outl-stream-pin", "100px");
    scroller.getBoundingClientRect = () => ({ top: 0, bottom: 600, left: 0, width: 800 }) as DOMRect;
    const seen: number[] = [];
    const ctl2 = createBlockDragSelect({
      root: () => document.querySelector("main")!,
      scroller: () => scroller,
      hitTest: (_x, y) => (seen.push(y), under),
      requestFrame: (cb) => (frames.push(cb), frames.length),
      cancelFrame: () => {},
    });
    down(ctl2, body("a"));
    seen.length = 0;
    move(10, 20, body("b"));
    expect(seen[0]).toBe(100);
    expect(appState.visualAnchorId).toBe("a");
    scroller.scrollTop = 50;
    // pointer at 110 is inside the edge band of a bare scroller (0..40) no more,
    // and inside the band that starts at the pin (100..140).
    move(10, 110, body("b"));
    frames.at(-1)!(0);
    expect(scroller.scrollTop).toBeLessThan(50);
    up(10, 110);
    ctl.dispose();
    ctl2.dispose();
  });
});
