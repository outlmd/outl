/**
 * The math behind the image viewer's pinch, pan and double tap.
 *
 * Pure on purpose: the gesture plumbing lives in `ImageViewer.tsx`, and
 * this is what decides where the image ends up. Points are relative to
 * the centre of the stage, which is also the image's transform origin,
 * so a content point `c` draws at `t + scale * c`.
 */

export interface Point {
  x: number;
  y: number;
}

/** `translate(x, y) scale(scale)`, applied with the origin at the centre. */
export interface ZoomState extends Point {
  scale: number;
}

export const MIN_SCALE = 1;
export const MAX_SCALE = 5;
/** Where a double tap lands: enough to read a screenshot's text. */
export const DOUBLE_TAP_SCALE = 2.5;

export const IDENTITY: ZoomState = { scale: 1, x: 0, y: 0 };

export function clampScale(scale: number): number {
  return Math.min(MAX_SCALE, Math.max(MIN_SCALE, scale));
}

function distance(a: Point, b: Point): number {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

function midpoint(a: Point, b: Point): Point {
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}

/** Keep content point `c` drawn at screen point `p` under `scale`. */
function anchor(c: Point, p: Point, scale: number): ZoomState {
  return { scale, x: p.x - scale * c.x, y: p.y - scale * c.y };
}

/** Content point drawn at screen point `p` under `state`. */
function contentAt(state: ZoomState, p: Point): Point {
  return { x: (p.x - state.x) / state.scale, y: (p.y - state.y) / state.scale };
}

/**
 * Two fingers moved from `from` to `to`, starting at `start`. Scale
 * follows the distance between them; the content that was under their
 * midpoint stays under it, which is what makes a pinch feel attached.
 */
export function pinch(
  start: ZoomState,
  from: readonly [Point, Point],
  to: readonly [Point, Point],
): ZoomState {
  const d0 = distance(from[0], from[1]);
  const ratio = d0 > 0 ? distance(to[0], to[1]) / d0 : 1;
  const scale = clampScale(start.scale * ratio);
  return anchor(
    contentAt(start, midpoint(from[0], from[1])),
    midpoint(to[0], to[1]),
    scale,
  );
}

/** One finger drags a zoomed image. At 1x there is nothing to reveal. */
export function pan(start: ZoomState, from: Point, to: Point): ZoomState {
  if (start.scale <= MIN_SCALE) return start;
  return {
    scale: start.scale,
    x: start.x + (to.x - from.x),
    y: start.y + (to.y - from.y),
  };
}

/** After the fingers lift: back at 1x the image re-centres. */
export function settle(state: ZoomState): ZoomState {
  return state.scale <= MIN_SCALE ? IDENTITY : state;
}

/** Double tap: zoom in around the tap, or back out to fit. */
export function toggleZoom(state: ZoomState, at: Point): ZoomState {
  if (state.scale > MIN_SCALE) return IDENTITY;
  return anchor(contentAt(state, at), at, DOUBLE_TAP_SCALE);
}
