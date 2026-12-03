import { createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { Portal } from "solid-js/web";

import {
  IDENTITY,
  pan,
  pinch,
  settle,
  toggleZoom,
  type Point,
  type ZoomState,
} from "../lib/pinch-zoom";

export interface ImageViewerProps {
  /** What the block's `<img>` showed: a remote URL or a local asset's
   *  `data:` URL. */
  src: string;
  alt: string;
  onClose: () => void;
}

/** A finger that travels less than this is a tap, not a drag. */
const TAP_SLOP_PX = 10;
/** Two taps this close in time and space are a double tap. */
const DOUBLE_TAP_MS = 300;
const DOUBLE_TAP_SLOP_PX = 30;

/**
 * A block image, full screen, with pinch-to-zoom inside it.
 *
 * The app's viewport is locked (`index.html`: `user-scalable=no`), so
 * this is where pinch went: whoever pinched the journal to read a
 * screenshot or a chart taps the image instead and pinches here.
 * Text size is Dynamic Type's job, not the pinch's.
 *
 * Gestures: two fingers zoom around their midpoint, one finger pans a
 * zoomed image, double tap toggles between fit and 2.5x. Closing is the
 * button or Escape, never a single tap, so a slow double tap cannot
 * close the image the user was trying to zoom into.
 *
 * Every event stops here. The viewer is opened from inside a block row
 * and Solid's delegated events climb out of a `<Portal>` back to its
 * host, so a tap in here would otherwise also start an edit underneath.
 */
export function ImageViewer(props: ImageViewerProps): JSX.Element {
  const [zoom, setZoom] = createSignal<ZoomState>(IDENTITY);
  let stage: HTMLDivElement | undefined;

  const pointers = new Map<number, Point>();
  let start: ZoomState = IDENTITY;
  let startPoints: Point[] = [];
  let moved = false;
  let multiTouch = false;
  let lastTap: { at: number; p: Point } | null = null;

  /** Pointer position relative to the stage centre (the transform origin). */
  function local(e: PointerEvent): Point {
    const r = stage?.getBoundingClientRect();
    const cx = r ? r.left + r.width / 2 : 0;
    const cy = r ? r.top + r.height / 2 : 0;
    return { x: e.clientX - cx, y: e.clientY - cy };
  }

  /** A finger joined or left: the gesture restarts from where it is. */
  function rebase() {
    start = zoom();
    startPoints = [...pointers.values()];
  }

  function onPointerDown(e: PointerEvent) {
    e.stopPropagation();
    try {
      stage?.setPointerCapture?.(e.pointerId);
    } catch {
      // A synthetic or already-released pointer cannot be captured; the
      // gesture still works from the stage's own events.
    }
    pointers.set(e.pointerId, local(e));
    if (pointers.size === 1) {
      moved = false;
      multiTouch = false;
    } else {
      multiTouch = true;
    }
    rebase();
  }

  function onPointerMove(e: PointerEvent) {
    e.stopPropagation();
    if (!pointers.has(e.pointerId)) return;
    pointers.set(e.pointerId, local(e));
    const now = [...pointers.values()];
    if (now.length >= 2 && startPoints.length >= 2) {
      setZoom(
        pinch(start, [startPoints[0], startPoints[1]], [now[0], now[1]]),
      );
      return;
    }
    const from = startPoints[0];
    if (!from) return;
    if (Math.hypot(now[0].x - from.x, now[0].y - from.y) > TAP_SLOP_PX) {
      moved = true;
    }
    setZoom(pan(start, from, now[0]));
  }

  function onTap(p: Point) {
    const at = performance.now();
    const prev = lastTap;
    if (
      prev &&
      at - prev.at < DOUBLE_TAP_MS &&
      Math.hypot(p.x - prev.p.x, p.y - prev.p.y) < DOUBLE_TAP_SLOP_PX
    ) {
      setZoom(toggleZoom(zoom(), p));
      lastTap = null;
      return;
    }
    lastTap = { at, p };
  }

  function onPointerEnd(e: PointerEvent) {
    e.stopPropagation();
    if (!pointers.has(e.pointerId)) return;
    pointers.delete(e.pointerId);
    if (pointers.size > 0) {
      rebase();
      return;
    }
    setZoom(settle(zoom()));
    if (e.type === "pointerup" && !moved && !multiTouch) onTap(local(e));
  }

  onMount(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") props.onClose();
    };
    document.addEventListener("keydown", onKey);
    onCleanup(() => document.removeEventListener("keydown", onKey));
  });

  const transform = () => {
    const z = zoom();
    return `translate(${z.x}px, ${z.y}px) scale(${z.scale})`;
  };

  return (
    <Portal mount={document.body}>
      <div
        data-testid="image-viewer"
        role="dialog"
        aria-modal="true"
        aria-label={props.alt || "Image"}
        class="outl-fade-in fixed inset-0 z-[70] bg-black"
        onClick={(e) => e.stopPropagation()}
        onContextMenu={(e) => e.stopPropagation()}
      >
        <div
          ref={stage}
          data-testid="image-viewer-stage"
          class="flex h-full w-full touch-none items-center justify-center overflow-hidden"
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerEnd}
          onPointerCancel={onPointerEnd}
        >
          <img
            src={props.src}
            alt={props.alt}
            draggable={false}
            class="max-h-full max-w-full object-contain will-change-transform"
            style={{ transform: transform() }}
          />
        </div>
        <button
          type="button"
          aria-label="Close image"
          class="absolute right-3 flex h-11 w-11 items-center justify-center rounded-full bg-black/50 text-white"
          style="top: max(var(--safe-area-inset-top), 12px);"
          onClick={(e) => {
            e.stopPropagation();
            props.onClose();
          }}
        >
          <svg
            width="18"
            height="18"
            viewBox="0 0 18 18"
            fill="none"
            stroke="currentColor"
            stroke-width="2"
            stroke-linecap="round"
            aria-hidden="true"
          >
            <path d="M4 4l10 10M14 4L4 14" />
          </svg>
        </button>
      </div>
    </Portal>
  );
}
