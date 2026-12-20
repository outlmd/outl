/**
 * Two-finger vertical pinch and spread, as one global recogniser.
 *
 * The rows that react to it (a task in the tasks sheet, a TODO with
 * children in the outline) sit under `touch-action: pan-y` and inside a
 * scroller. Per-row listeners would each have to fight the scroll and
 * each other for the second finger, so there is one recogniser on the
 * document: it resolves the target from the midpoint of the two touches
 * and tells it what happened with an `outlpinch` event. A target says
 * only what a pinch means to it.
 *
 * Touch events, not pointer events. Once WebKit starts panning a
 * `touch-action: pan-y` element it cancels the pointers, but touch
 * events keep flowing, and a pinch that begins as a drag has to survive.
 *
 * The measure is the vertical gap between the fingers. The gesture
 * reads as "open this up" / "fold this", which is a vertical idea in a
 * vertical list, and a horizontal two-finger drag stays free for what
 * else may claim it.
 *
 * Every listener is passive, and nothing calls `preventDefault`. A
 * non-passive `touchmove` on the document makes the browser wait on
 * this script before it moves *any* scroll in the app, to serve a
 * gesture used a few times a day (root invariant 15). Nothing needs
 * stopping anyway: a two-finger pan scrolls by the fingers' midpoint,
 * and a vertical spread or pinch keeps the midpoint roughly still.
 *
 * Targets own the buzz: whether anything changed is theirs to know, and
 * a haptic says something changed.
 */

/** Gap change, in CSS px, that turns two fingers into a gesture. */
export const SPREAD_MIN_PX = 40;

export const PINCH_EVENT = "outlpinch";
export const PINCH_TARGET_ATTR = "data-pinch-target";

export type PinchDirection = "spread" | "pinch";

export interface PinchDetail {
  direction: PinchDirection;
}

declare module "solid-js" {
  namespace JSX {
    interface CustomEvents {
      outlpinch: CustomEvent<PinchDetail>;
    }
  }
}

/** Which way the gap moved, or `null` while it has not moved enough. */
export function classifySpread(startGap: number, gap: number): PinchDirection | null {
  if (gap - startGap >= SPREAD_MIN_PX) return "spread";
  if (startGap - gap >= SPREAD_MIN_PX) return "pinch";
  return null;
}

export interface PinchSpreadOptions {
  /** What sits at a point. Injectable because jsdom computes no layout. */
  hitTest?: (x: number, y: number) => Element | null;
}

/**
 * Fingers on the screen right now, as the document saw them.
 *
 * A pointer recogniser only hears the pointers that started on its own
 * element, and a spread puts its two fingers on two different rows, so
 * the row under the first finger never learns there is a second one.
 * This is the one place that sees every touch. Written only by the
 * installed recogniser; `0` when none is installed (tests, a browser
 * without touch), which reads as "no second finger" and changes nothing.
 */
let fingers = 0;

export function fingersDown(): number {
  return fingers;
}

const gapOf = (t: TouchList) => Math.abs(t[0].clientY - t[1].clientY);

/**
 * Install the recogniser on `doc`. Returns the uninstall, for tests;
 * the app installs once at boot and never removes it.
 */
export function installPinchSpread(doc: Document, opts: PinchSpreadOptions = {}): () => void {
  const hitTest = opts.hitTest ?? ((x, y) => doc.elementFromPoint(x, y));

  let target: Element | null = null;
  let startGap = 0;
  let fired = false;
  // A third finger, or a gesture that began with no target, is dead
  // until every finger lifts.
  let aborted = false;

  function reset() {
    target = null;
    fired = false;
    aborted = false;
  }

  function onTouchStart(e: TouchEvent) {
    const n = e.touches.length;
    fingers = n;
    if (n > 2) {
      aborted = true;
      target = null;
      return;
    }
    if (n !== 2 || aborted || target) return;
    const [a, b] = [e.touches[0], e.touches[1]];
    const hit = hitTest((a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2);
    const found = hit?.closest(`[${PINCH_TARGET_ATTR}]`) ?? null;
    if (!found) {
      aborted = true;
      return;
    }
    target = found;
    startGap = gapOf(e.touches);
    fired = false;
  }

  function onTouchMove(e: TouchEvent) {
    if (!target || aborted || fired || e.touches.length !== 2) return;
    const direction = classifySpread(startGap, gapOf(e.touches));
    if (!direction) return;
    fired = true;
    target.dispatchEvent(
      new CustomEvent<PinchDetail>(PINCH_EVENT, { detail: { direction } }),
    );
  }

  function onTouchEnd(e: TouchEvent) {
    fingers = e.touches.length;
    if (e.touches.length < 2) {
      if (e.touches.length === 0) reset();
      else {
        // One finger left: the gesture is over, but a new second finger
        // must not start another one until all lift.
        target = null;
        aborted = true;
      }
    }
  }

  doc.addEventListener("touchstart", onTouchStart, { passive: true });
  doc.addEventListener("touchmove", onTouchMove, { passive: true });
  doc.addEventListener("touchend", onTouchEnd, { passive: true });
  doc.addEventListener("touchcancel", onTouchEnd, { passive: true });
  return () => {
    fingers = 0;
    doc.removeEventListener("touchstart", onTouchStart);
    doc.removeEventListener("touchmove", onTouchMove);
    doc.removeEventListener("touchend", onTouchEnd);
    doc.removeEventListener("touchcancel", onTouchEnd);
  };
}
