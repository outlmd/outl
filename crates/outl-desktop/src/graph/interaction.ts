/**
 * Pointer, wheel and key handling for the graph canvas, as a state
 * machine with no DOM in it.
 *
 * The canvas feeds it pointer positions in CSS px relative to itself and
 * gets callbacks back through `InteractionSink`. Hit-testing, the worker
 * and the selection all live behind the sink, so the tests drive every
 * gesture with plain numbers.
 *
 * The rules a user feels:
 * - a press that travels past `DRAG_SLOP_PX` is a drag and never opens or
 *   selects; less is a click;
 * - dragging a node holds it under the pointer (the worker sees
 *   drag-start / drag / drag-end, so its neighbours follow); release lets
 *   it float back unless Shift was held, which pins it;
 * - a double click opens, except on a pinned node, where it only unpins;
 * - dragging the background pans, the wheel zooms at the cursor.
 */

import { DRAG_SLOP_PX } from "../lib/block-drag-select";
import type { LayoutInMessage } from "./layout";

/** Screen = world * k + (x, y). */
export interface View {
  x: number;
  y: number;
  k: number;
}

export interface PointerInput {
  /** CSS px relative to the canvas. */
  x: number;
  y: number;
  shift: boolean;
}

export interface WheelInput {
  deltaY: number;
  deltaMode: number;
  ctrlKey: boolean;
}

export interface InteractionSink {
  /** Node under a screen point, or `null`. */
  hit(sx: number, sy: number): number | null;
  send(msg: LayoutInMessage): void;
  select(i: number | null): void;
  selected(): number | null;
  open(i: number): void;
  hover(i: number | null): void;
  redraw(): void;
  size(): { width: number; height: number };
  /** The view that frames the whole graph (key `0`). */
  fit(): View;
  now(): number;
}

const MIN_ZOOM = 0.03;
const MAX_ZOOM = 6;
/** Two clicks on the same node closer than this are a double click. */
const DOUBLE_CLICK_MS = 400;
const KEY_ZOOM_STEP = 1.25;
const FIT_MAX_ZOOM = 2;

function clampZoom(k: number): number {
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, k));
}

export function screenToWorld(v: View, sx: number, sy: number): [number, number] {
  return [(sx - v.x) / v.k, (sy - v.y) / v.k];
}

export function worldToScreen(v: View, wx: number, wy: number): [number, number] {
  return [wx * v.k + v.x, wy * v.k + v.y];
}

/** Scale by `factor` keeping the world point under `(sx, sy)` fixed. */
export function zoomAt(v: View, sx: number, sy: number, factor: number): View {
  const k = clampZoom(v.k * factor);
  const [wx, wy] = screenToWorld(v, sx, sy);
  return { k, x: sx - wx * k, y: sy - wy * k };
}

/** Put world point `(wx, wy)` at the centre of a `w × h` canvas. */
export function centerOn(v: View, wx: number, wy: number, w: number, h: number): View {
  return { k: v.k, x: w / 2 - wx * v.k, y: h / 2 - wy * v.k };
}

/** Zoom factor for one wheel event. A trackpad pinch arrives as a wheel
 *  with `ctrlKey` and small deltas, so it gets a steeper curve. */
export function wheelFactor(deltaY: number, deltaMode: number, ctrlKey: boolean): number {
  const px = deltaMode === 1 ? deltaY * 16 : deltaMode === 2 ? deltaY * 400 : deltaY;
  return Math.exp(-px * (ctrlKey ? 0.01 : 0.002));
}

/** The view that frames every finite point of `xy` in a `w × h` canvas. */
export function fitView(xy: Float32Array, w: number, h: number, pad = 48): View {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let i = 0; i + 1 < xy.length; i += 2) {
    const x = xy[i]!;
    const y = xy[i + 1]!;
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    minX = Math.min(minX, x);
    maxX = Math.max(maxX, x);
    minY = Math.min(minY, y);
    maxY = Math.max(maxY, y);
  }
  if (!Number.isFinite(minX)) return { x: w / 2, y: h / 2, k: 1 };
  const bw = Math.max(1, maxX - minX);
  const bh = Math.max(1, maxY - minY);
  const k = clampZoom(
    Math.min(FIT_MAX_ZOOM, Math.max(1, w - 2 * pad) / bw, Math.max(1, h - 2 * pad) / bh),
  );
  return centerOn({ x: 0, y: 0, k }, (minX + maxX) / 2, (minY + maxY) / 2, w, h);
}

/** Write the dragged node's pointer position over a worker batch, so a
 *  drag never waits a round-trip to show. */
export function applyDragOverride(xy: Float32Array, drag: DragState | null): void {
  if (!drag || 2 * drag.i + 1 >= xy.length) return;
  xy[2 * drag.i] = drag.x;
  xy[2 * drag.i + 1] = drag.y;
}

/** The node held under the pointer, in world coordinates. */
export interface DragState {
  i: number;
  x: number;
  y: number;
}

type Gesture =
  | { kind: "idle" }
  | { kind: "press-node"; i: number; sx: number; sy: number; shift: boolean }
  | { kind: "drag-node"; i: number; shift: boolean }
  | { kind: "press-bg"; sx: number; sy: number; view: View }
  | { kind: "pan"; sx: number; sy: number; view: View };

export function createInteraction(sink: InteractionSink) {
  let gesture: Gesture = { kind: "idle" };
  let lastClick: { i: number; at: number } | null = null;

  const state = {
    view: { x: 0, y: 0, k: 1 } as View,
    drag: null as DragState | null,
    hovered: null as number | null,
    pinned: new Set<number>(),
    down,
    move,
    up,
    cancel,
    leave,
    wheel,
    key,
  };

  function setHover(i: number | null) {
    if (state.hovered === i) return;
    state.hovered = i;
    sink.hover(i);
    sink.redraw();
  }

  function dragTo(i: number, p: PointerInput) {
    const [x, y] = screenToWorld(state.view, p.x, p.y);
    state.drag = { i, x, y };
    sink.redraw();
    return [x, y] as const;
  }

  function down(p: PointerInput) {
    const i = sink.hit(p.x, p.y);
    gesture =
      i === null
        ? { kind: "press-bg", sx: p.x, sy: p.y, view: state.view }
        : { kind: "press-node", i, sx: p.x, sy: p.y, shift: p.shift };
  }

  function move(p: PointerInput) {
    switch (gesture.kind) {
      case "idle":
        setHover(sink.hit(p.x, p.y));
        return;
      case "press-node": {
        if (Math.hypot(p.x - gesture.sx, p.y - gesture.sy) <= DRAG_SLOP_PX) return;
        const { i } = gesture;
        gesture = { kind: "drag-node", i, shift: gesture.shift || p.shift };
        const [x, y] = dragTo(i, p);
        sink.send({ type: "drag-start", i, x, y });
        return;
      }
      case "drag-node": {
        gesture.shift = gesture.shift || p.shift;
        const [x, y] = dragTo(gesture.i, p);
        sink.send({ type: "drag", i: gesture.i, x, y });
        return;
      }
      case "press-bg":
        if (Math.hypot(p.x - gesture.sx, p.y - gesture.sy) <= DRAG_SLOP_PX) return;
        gesture = { kind: "pan", sx: gesture.sx, sy: gesture.sy, view: gesture.view };
        pan(p, gesture);
        return;
      case "pan":
        pan(p, gesture);
        return;
    }
  }

  function pan(p: PointerInput, g: { sx: number; sy: number; view: View }) {
    state.view = { k: g.view.k, x: g.view.x + p.x - g.sx, y: g.view.y + p.y - g.sy };
    sink.redraw();
  }

  function endDrag(i: number, shift: boolean) {
    const pin = shift || state.pinned.has(i);
    if (pin) state.pinned.add(i);
    state.drag = null;
    sink.send({ type: "drag-end", i, pin });
    sink.redraw();
  }

  function click(i: number) {
    const now = sink.now();
    const double = lastClick?.i === i && now - lastClick.at <= DOUBLE_CLICK_MS;
    lastClick = double ? null : { i, at: now };
    if (!double) {
      sink.select(i);
      return;
    }
    if (state.pinned.delete(i)) {
      sink.send({ type: "unpin", i });
      return;
    }
    sink.open(i);
  }

  function up(p: PointerInput) {
    const g = gesture;
    gesture = { kind: "idle" };
    if (g.kind === "press-node") click(g.i);
    else if (g.kind === "drag-node") endDrag(g.i, g.shift || p.shift);
    else if (g.kind === "press-bg") {
      lastClick = null;
      sink.select(null);
    }
  }

  function cancel() {
    const g = gesture;
    gesture = { kind: "idle" };
    if (g.kind === "drag-node") endDrag(g.i, g.shift);
  }

  function leave() {
    if (gesture.kind === "idle") setHover(null);
  }

  function wheel(p: PointerInput, w: WheelInput) {
    state.view = zoomAt(state.view, p.x, p.y, wheelFactor(w.deltaY, w.deltaMode, w.ctrlKey));
    sink.redraw();
  }

  /** Returns whether the key was the graph's (so the caller can
   *  `preventDefault`). */
  function key(k: string): boolean {
    const { width, height } = sink.size();
    switch (k) {
      case "+":
      case "=":
        state.view = zoomAt(state.view, width / 2, height / 2, KEY_ZOOM_STEP);
        break;
      case "-":
      case "_":
        state.view = zoomAt(state.view, width / 2, height / 2, 1 / KEY_ZOOM_STEP);
        break;
      case "0":
        state.view = sink.fit();
        break;
      case "Enter": {
        const i = sink.selected();
        if (i === null) return false;
        sink.open(i);
        return true;
      }
      default:
        return false;
    }
    sink.redraw();
    return true;
  }

  return state;
}
