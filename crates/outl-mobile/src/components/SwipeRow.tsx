import { JSX, createSignal, onCleanup } from "solid-js";

interface SwipeRowProps {
  children: JSX.Element;
  /** Triggered when the user swipes far enough to the left. */
  onSwipeLeft?: () => void;
  /** Label shown on the right action panel (e.g. "Delete"). */
  leftActionLabel?: string;
  /** Threshold in px to consider the swipe committed. */
  threshold?: number;
  /** Suppress the gesture entirely (e.g. a block-selection range is
   *  active — swipe-to-delete on one row mid-batch-op would silently
   *  drop it out of a range the user is about to indent/move/delete
   *  as a whole). The row still renders; only the drag is inert. */
  disabled?: boolean;
}

/**
 * Lightweight swipe-to-action wrapper. Tracks pointer drag, slides
 * the row horizontally, and fires `onSwipeLeft` if the drag passes
 * `threshold`. No external animation library needed.
 */
export function SwipeRow(props: SwipeRowProps): JSX.Element {
  const threshold = () => props.threshold ?? 96;
  const [offset, setOffset] = createSignal(0);
  const [animating, setAnimating] = createSignal(false);
  let startX = 0;
  let startY = 0;
  let active = false;
  let captured = false;
  // The pointer that owns the swipe. A second finger means a pinch or
  // spread (see `lib/pinch-spread.ts`), which must not drag the row.
  let pointerId: number | null = null;

  function abort() {
    active = false;
    pointerId = null;
    if (offset() !== 0) {
      setAnimating(true);
      setOffset(0);
    }
  }

  function onPointerDown(e: PointerEvent) {
    // A primary pointer is a new gesture, never a second finger: an up
    // the row never saw (it re-rendered under the finger) must not
    // turn the next swipe into an abort.
    if (active && !e.isPrimary) {
      abort();
      return;
    }
    if (props.disabled) return;
    if (e.pointerType === "mouse" && e.button !== 0) return;
    pointerId = e.pointerId;
    startX = e.clientX;
    startY = e.clientY;
    active = true;
    captured = false;
    setAnimating(false);
  }
  function onPointerMove(e: PointerEvent) {
    if (!active || e.pointerId !== pointerId) return;
    const dx = e.clientX - startX;
    const dy = e.clientY - startY;
    if (!captured) {
      // Decide gesture: only **leftward** horizontal moves of >8px
      // capture, since swipe-to-delete is left-only. This lets
      // rightward swipes pass through to the parent SwipeNavigator
      // — which is what handles previous-day on a left-edge swipe —
      // and stops us from grabbing the pointer for a gesture we
      // would have ignored anyway.
      if (dx < -8 && Math.abs(dx) > Math.abs(dy) * 1.5) {
        captured = true;
        (e.target as Element).setPointerCapture?.(e.pointerId);
      } else if (Math.abs(dy) > 10 || dx > 8) {
        // Vertical scroll, or rightward drag (page-nav territory)
        // — back off completely so we don't half-steal the gesture.
        active = false;
        return;
      } else {
        return;
      }
    }
    // Only allow swipe-left for delete (negative dx).
    const v = Math.min(0, dx);
    setOffset(v);
  }
  function commit() {
    if (offset() <= -threshold() && props.onSwipeLeft) {
      props.onSwipeLeft();
    }
    setAnimating(true);
    setOffset(0);
  }
  function onPointerUp() {
    if (!active) return;
    active = false;
    if (captured) commit();
  }
  function onPointerCancel() {
    if (!active) return;
    active = false;
    setAnimating(true);
    setOffset(0);
  }

  onCleanup(() => {
    active = false;
  });

  return (
    <div class="relative overflow-hidden">
      {/* `inset-y-px`, not `inset-y-0`. A row lands on a fractional y
          (162.4 and 223.4 are real values off a journal page), and a
          background is rasterised per element, so this panel and the
          opaque row that covers it rounded to different device pixels:
          a 1px line of red ran along the top and bottom of every row's
          right 96px, at rest, on every block in the outline. Inset by a
          point, the panel is strictly inside whatever the cover rounds
          to, so no rounding can expose it. Painting the colour on the
          clipping parent instead does NOT fix this — it only widens the
          same leak to the full row. */}
      <div
        class="absolute inset-y-px right-0 flex items-center justify-end bg-(--color-outl-destructive) px-5 text-subheadline font-semibold text-(--color-outl-destructive-fg)"
        style={{ width: `${threshold()}px` }}
      >
        {props.leftActionLabel ?? "Delete"}
      </div>
      <div
        class="relative bg-(--color-outl-bg)"
        style={{
          transform: `translateX(${offset()}px)`,
          transition: animating() ? "transform 180ms cubic-bezier(0.4, 0, 0.2, 1)" : "none",
          "touch-action": "pan-y",
        }}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerCancel}
      >
        {props.children}
      </div>
    </div>
  );
}
