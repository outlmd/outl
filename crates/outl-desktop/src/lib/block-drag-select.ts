/**
 * Mouse drag over the outline selects blocks, the way a native outliner
 * does.
 *
 * Inside one block a drag is an ordinary text selection. The moment the
 * pointer crosses into another row, the DOM selection is cleared and the
 * gesture becomes a Visual block range: anchor = the block the drag
 * started on, cursor = the block under the pointer. That is the same
 * two store fields `Shift+↓` and vim `V` write, so `Cmd+C`, `Backspace`
 * and every Visual op work on it unchanged, and there is no second
 * notion of "selected blocks" to drift.
 *
 * Shift+click extends the range from the current cursor (or from the
 * block being edited, which the blur commits).
 *
 * This is UI state over the store, so `outl-actions` is not involved.
 * Only rows of the open page's outline count: a backlink row draws a
 * block of another page and a batch op has nothing to do with it, the
 * rule `extendVisualRange` keeps for the keyboard.
 */

import { blockIdFromElement } from "@outl/shared/drag-drop";
import { readStreamPin } from "@outl/shared/journal-stream";
import { flattenVisible, visualRangeSet } from "@outl/shared/outline";

import { appState, setAppState, visibleRoots } from "./store";
import { exitVisual } from "./visual-handlers";

/** Movement past which a press is a drag, not a click. */
export const DRAG_SLOP_PX = 4;

/** Height of the band at the scroller's top and bottom edge that
 *  scrolls the page while a block range is being dragged. */
export const EDGE_PX = 40;

/** Fastest auto-scroll step, in px per frame, at the very edge. */
const MAX_SCROLL_STEP = 18;

export interface EditGate {
  /** No text is selected (a press-and-release, not a drag over text). */
  selectionCollapsedInBody: boolean;
  /** The gesture crossed into another row and became a block range. */
  dragCrossed: boolean;
  /** Farthest the pointer travelled from where it went down. */
  movedPx: number;
}

/** Does the click that ends a gesture open the block's editor? Only a
 *  plain click does: opening a textarea under a fresh text selection
 *  throws the selection away, and a block-range drag is not an edit. */
export function shouldStartEdit(g: EditGate): boolean {
  return g.selectionCollapsedInBody && !g.dragCrossed && g.movedPx <= DRAG_SLOP_PX;
}

/** The outline block `el` sits in, or `null` when it is not a row of
 *  the open page (a backlink row, the header, the gutter). */
export function outlineBlockIdAt(
  el: Element | null,
  visibleIds: readonly string[],
): string | null {
  if (!el || el.closest("[data-backlink-row]")) return null;
  const id = blockIdFromElement(el);
  return id !== null && visibleIds.includes(id) ? id : null;
}

/** Auto-scroll step for a pointer at `y` over a scroller spanning
 *  `top..bottom`: negative near the top, positive near the bottom,
 *  faster the closer to the edge, zero in between. */
export function edgeScrollDelta(y: number, top: number, bottom: number): number {
  if (y < top + EDGE_PX) {
    const depth = Math.min(EDGE_PX, top + EDGE_PX - y);
    return -Math.ceil((depth / EDGE_PX) * MAX_SCROLL_STEP);
  }
  if (y > bottom - EDGE_PX) {
    const depth = Math.min(EDGE_PX, y - (bottom - EDGE_PX));
    return Math.ceil((depth / EDGE_PX) * MAX_SCROLL_STEP);
  }
  return 0;
}

function isTextField(el: Element | null): boolean {
  return !!el?.closest("textarea, input, [contenteditable='true']");
}

/** Is there no text selected in block `id`'s row? Html is
 *  `user-select: none`, so pressing a control does not clear a selection
 *  left in another block: only a selection touching this row may veto
 *  its edit. With no id, any selection vetoes. */
function selectionCollapsedIn(root: ParentNode, id: string | undefined): boolean {
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0 || sel.isCollapsed) return true;
  if (id === undefined) return false;
  for (const row of root.querySelectorAll<HTMLElement>("[data-block-id]")) {
    if (row.dataset.blockId !== id || row.closest("[data-backlink-row]")) continue;
    for (let i = 0; i < sel.rangeCount; i++) {
      if (sel.getRangeAt(i).intersectsNode(row)) return false;
    }
  }
  return true;
}

function setRange(anchor: string, cursor: string) {
  setAppState({ visualAnchorId: anchor, mode: "vim-visual", selectedBlockId: cursor });
}

export interface DragSelectOptions {
  /** The `<main>` the `data-block-drag` marker goes on. */
  root: () => HTMLElement | undefined;
  /** The element that scrolls the outline. */
  scroller: () => HTMLElement | undefined;
  hitTest?: (x: number, y: number) => Element | null;
  requestFrame?: (cb: FrameRequestCallback) => number;
  cancelFrame?: (handle: number) => void;
}

interface Gesture {
  startId: string;
  x0: number;
  y0: number;
  x: number;
  y: number;
  moved: number;
  crossed: boolean;
}

/** What the last finished gesture did, read once by the edit gate. */
interface Outcome {
  crossed: boolean;
  moved: number;
  shift: boolean;
}

export interface BlockDragSelect {
  onPointerDown(e: PointerEvent): void;
  onMouseDown(e: MouseEvent): void;
  /** May the click that just landed open block `id`'s editor? Consumes
   *  the gesture's outcome, so a later keyboard path is never vetoed.
   *  A yes leaves Visual: a press inside the range keeps it so a drag can
   *  start there, but `detectMode` checks Visual before focus, so an
   *  editor opened under it would send every key to the range ops. */
  allowEdit(id?: string): boolean;
  dispose(): void;
}

export function createBlockDragSelect(opts: DragSelectOptions): BlockDragSelect {
  const hitTest =
    opts.hitTest ?? ((x: number, y: number) => document.elementFromPoint(x, y));
  const requestFrame = opts.requestFrame ?? ((cb) => requestAnimationFrame(cb));
  const cancelFrame = opts.cancelFrame ?? ((h) => cancelAnimationFrame(h));

  let gesture: Gesture | null = null;
  let outcome: Outcome | null = null;
  let frame: number | null = null;

  /** The row under the pointer. A pointer in the gutter beside the
   *  column misses every row, so the miss retries down the middle of
   *  the scroller: vertical position is what picks the row. */
  function rowAt(x: number, y: number, ids: readonly string[]): string | null {
    const scroller = opts.scroller();
    const rect = scroller?.getBoundingClientRect();
    // A pointer over the pinned day heading hits no row; the first row
    // below it is the one the drag is reaching for.
    const pin = readStreamPin(scroller);
    const py = rect && pin > 0 ? Math.max(y, rect.top + pin) : y;
    const hit = outlineBlockIdAt(hitTest(x, py), ids);
    if (hit) return hit;
    if (!rect || rect.width === 0) return null;
    return outlineBlockIdAt(hitTest(rect.left + rect.width / 2, py), ids);
  }

  function markDragging(on: boolean) {
    const root = opts.root();
    if (!root) return;
    if (on) {
      root.setAttribute("data-block-drag", "");
      // The native selection would keep growing under the pointer;
      // the range is the selection now.
      root.style.userSelect = "none";
      root.style.setProperty("-webkit-user-select", "none");
    } else {
      root.removeAttribute("data-block-drag");
      root.style.userSelect = "";
      root.style.removeProperty("-webkit-user-select");
    }
  }

  function track(x: number, y: number) {
    const g = gesture;
    if (!g) return;
    const id = rowAt(x, y, flattenVisible(visibleRoots()));
    if (!id) return;
    if (!g.crossed) {
      if (id === g.startId) return;
      g.crossed = true;
      window.getSelection()?.removeAllRanges();
      // A drag that began beside an open editor still leaves it: the
      // blur is the commit.
      const active = document.activeElement;
      if (active instanceof HTMLElement && isTextField(active)) active.blur();
      markDragging(true);
      setRange(g.startId, id);
      return;
    }
    // WebKit began a text selection on mousedown and goes on extending it
    // under the pointer; `user-select: none` set mid-gesture does not stop
    // it, so it is cleared on every move or it paints across the range.
    window.getSelection()?.removeAllRanges();
    if (appState.selectedBlockId !== id) setAppState("selectedBlockId", id);
  }

  function tick() {
    frame = null;
    const g = gesture;
    if (!g) return;
    const scroller = opts.scroller();
    if (g.crossed && scroller) {
      const rect = scroller.getBoundingClientRect();
      // The edge band starts below the pinned heading: inside it the
      // pointer is over the heading and no row can be reached.
      const delta = edgeScrollDelta(g.y, rect.top + readStreamPin(scroller), rect.bottom);
      if (delta !== 0) {
        scroller.scrollTop += delta;
        track(g.x, g.y);
      }
    }
    frame = requestFrame(tick);
  }

  function onMove(e: PointerEvent) {
    const g = gesture;
    if (!g) return;
    g.x = e.clientX;
    g.y = e.clientY;
    g.moved = Math.max(g.moved, Math.hypot(g.x - g.x0, g.y - g.y0));
    track(g.x, g.y);
  }

  function finish() {
    const g = gesture;
    gesture = null;
    document.removeEventListener("pointermove", onMove);
    document.removeEventListener("pointerup", onUp);
    document.removeEventListener("pointercancel", onUp);
    if (frame !== null) cancelFrame(frame);
    frame = null;
    if (!g) return;
    if (g.crossed) window.getSelection()?.removeAllRanges();
    markDragging(false);
    outcome = { crossed: g.crossed, moved: g.moved, shift: false };
    // The click this gesture produces lands in the same task; a gesture
    // that produced none must not veto whatever opens an editor next.
    setTimeout(() => {
      if (outcome && !outcome.shift) outcome = null;
    }, 0);
  }

  function onUp(e: PointerEvent) {
    onMove(e);
    finish();
  }

  function onPointerDown(e: PointerEvent) {
    if (e.button !== 0) return;
    const target = e.target instanceof Element ? e.target : null;
    if (isTextField(target)) return;
    const id = outlineBlockIdAt(target, flattenVisible(visibleRoots()));
    if (!id) return;
    outcome = null;
    if (e.shiftKey) return; // `onMouseDown` owns the extend.
    if (appState.mode === "vim-visual") {
      const range = visualRangeSet(
        appState.visualAnchorId,
        appState.selectedBlockId,
        visibleRoots(),
      );
      if (!range?.has(id)) exitVisual();
    }
    finish();
    gesture = {
      startId: id,
      x0: e.clientX,
      y0: e.clientY,
      x: e.clientX,
      y: e.clientY,
      moved: 0,
      crossed: false,
    };
    document.addEventListener("pointermove", onMove);
    document.addEventListener("pointerup", onUp);
    document.addEventListener("pointercancel", onUp);
    frame = requestFrame(tick);
  }

  function onMouseDown(e: MouseEvent) {
    if (e.button !== 0 || !e.shiftKey) return;
    const target = e.target instanceof Element ? e.target : null;
    if (isTextField(target)) return;
    const id = outlineBlockIdAt(target, flattenVisible(visibleRoots()));
    if (!id) return;
    // No native text-selection extend: the range is the answer.
    e.preventDefault();
    window.getSelection()?.removeAllRanges();
    const editing = appState.editingBlockId;
    if (editing) {
      const active = document.activeElement;
      if (active instanceof HTMLElement) active.blur();
    }
    const anchor =
      editing ??
      (appState.mode === "vim-visual" ? appState.visualAnchorId : null) ??
      appState.selectedBlockId ??
      id;
    setRange(anchor, id);
    outcome = { crossed: false, moved: 0, shift: true };
  }

  function allowEdit(id?: string): boolean {
    const o = outcome;
    outcome = null;
    if (o?.shift) return false;
    const ok = shouldStartEdit({
      selectionCollapsedInBody: selectionCollapsedIn(opts.root() ?? document, id),
      dragCrossed: o?.crossed ?? false,
      movedPx: o?.moved ?? 0,
    });
    if (ok && appState.mode === "vim-visual") exitVisual();
    return ok;
  }

  return { onPointerDown, onMouseDown, allowEdit, dispose: finish };
}
