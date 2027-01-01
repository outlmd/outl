/**
 * Drag-to-reorder for the toolbar button list: the pure geometry plus
 * the pointer session that uses it. The dragged row is only translated,
 * never moved in the DOM (that would drop the pointer capture), and the
 * new order is committed once, on drop.
 */

import { createSignal, onCleanup } from "solid-js";
import { edgeScrollDelta } from "@outl/shared/drag-drop";

/** Where the dragged row lands for a pointer at `y`: the number of other
 *  rows whose midpoint sits above it. */
export function targetIndex(y: number, midpoints: readonly number[], from: number): number {
  return midpoints.filter((mid, i) => i !== from && y > mid).length;
}

/** `list` with the item at `from` moved to `to`. */
export function moveItem<T>(list: readonly T[], from: number, to: number): T[] {
  const next = [...list];
  const [item] = next.splice(from, 1);
  if (item !== undefined) next.splice(to, 0, item);
  return next;
}

/** How far row `index` steps aside while row `from` hovers over `to`. */
export function rowShift(index: number, from: number, to: number, height: number): number {
  if (index > from && index <= to) return -height;
  if (index < from && index >= to) return height;
  return 0;
}

const EDGE = 64;
const MAX_STEP = 10;

export interface DragState {
  from: number;
  to: number;
  dy: number;
  height: number;
}

export function createRowDrag(onDrop: (from: number, to: number) => void) {
  const [drag, setDrag] = createSignal<DragState | null>(null);
  let pointerId: number | null = null;
  let scroller: HTMLElement | null = null;
  let midpoints: number[] = [];
  let startY = 0;
  let clientY = 0;
  let frame: number | undefined;

  /** Content coordinates, so scrolling mid-drag keeps the midpoints valid. */
  const contentY = () => clientY + (scroller?.scrollTop ?? 0);

  function track() {
    const d = drag();
    if (!d) return;
    const y = contentY();
    setDrag({ ...d, dy: y - startY, to: targetIndex(y, midpoints, d.from) });
  }

  function autoScroll() {
    if (scroller) {
      const box = scroller.getBoundingClientRect();
      // A box too short for two bands would scroll wherever the pointer is.
      const step =
        box.height > EDGE * 2
          ? edgeScrollDelta(clientY, box.top, box.bottom, EDGE, MAX_STEP)
          : 0;
      if (step !== 0) {
        scroller.scrollTop += step;
        track();
      }
    }
    frame = requestAnimationFrame(autoScroll);
  }

  function end() {
    pointerId = null;
    if (frame !== undefined) cancelAnimationFrame(frame);
    frame = undefined;
    setDrag(null);
  }
  onCleanup(end);

  return {
    drag,
    start(e: PointerEvent & { currentTarget: Element }, index: number) {
      if (pointerId !== null || (e.pointerType === "mouse" && e.button !== 0)) return;
      const list = e.currentTarget.closest("[data-toolbar-list]");
      if (!list) return;
      e.preventDefault();
      e.currentTarget.setPointerCapture?.(e.pointerId);
      pointerId = e.pointerId;
      scroller = e.currentTarget.closest<HTMLElement>(".ios-scroll");
      clientY = e.clientY;
      startY = contentY();
      const offset = scroller?.scrollTop ?? 0;
      const boxes = [...list.querySelectorAll("[data-toolbar-row]")].map((row) =>
        row.getBoundingClientRect(),
      );
      midpoints = boxes.map((b) => b.top + b.height / 2 + offset);
      setDrag({ from: index, to: index, dy: 0, height: boxes[index]?.height ?? 0 });
      frame = requestAnimationFrame(autoScroll);
    },
    move(e: PointerEvent) {
      if (e.pointerId !== pointerId) return;
      clientY = e.clientY;
      track();
    },
    drop(e: PointerEvent) {
      if (e.pointerId !== pointerId) return;
      clientY = e.clientY;
      track();
      const d = drag();
      end();
      if (d && d.to !== d.from) onDrop(d.from, d.to);
    },
    cancel(e: PointerEvent) {
      if (e.pointerId === pointerId) end();
    },
  };
}
