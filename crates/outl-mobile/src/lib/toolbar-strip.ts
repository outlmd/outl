/**
 * Layout maths of the keyboard toolbar's scrolling strip. When the row
 * overflows, the gap moves around 4px so the strip edge cuts through the
 * next button, leaving most of it in view under a smooth fade.
 *
 * Mirrored by `OutlKit/Toolbar/ToolbarStrip.swift`. Both read
 * `toolbar-strip-cases.json`.
 */

export const BASE_GAP = 4;
const MAX_GAP = 8;
/** Share of the cut button that stays inside the strip. */
const PEEK_MIN = 0.55;
const PEEK_MAX = 0.75;
export const FADE_WIDTH = 32;
/** Mask alpha from the strip edge inwards, evenly spaced. */
export const FADE_ALPHAS = [0, 0.4, 0.75, 0.94, 1];
/** Share of a button that may sit outside the strip and still fire. */
const TAP_SLACK = 0.2;

export type FadeEdges = "none" | "start" | "end" | "both";

export interface StripLayout {
  overflows: boolean;
  /** Space between buttons, in px. */
  gap: number;
  /** How much of the cut button shows at the start, in px. 0 when none. */
  peek: number;
}

/** Which sides hide content. The 1px slack absorbs fractional scroll
 *  positions on scaled screens. */
export function fadeEdges(
  scrollLeft: number,
  scrollWidth: number,
  clientWidth: number,
): FadeEdges {
  const start = scrollLeft > 1;
  const end = scrollWidth - clientWidth - scrollLeft > 1;
  if (start && end) return "both";
  if (start) return "start";
  return end ? "end" : "none";
}

export function stripLayout(widths: readonly number[], viewport: number): StripLayout {
  const natural =
    widths.reduce((sum, width) => sum + width, 0) + BASE_GAP * Math.max(0, widths.length - 1);
  if (viewport <= 0 || natural <= viewport + 1) {
    return { overflows: false, gap: BASE_GAP, peek: 0 };
  }
  let best = { overflows: true, gap: BASE_GAP, peek: 0 };
  let distance = Infinity;
  let buttons = 0;
  // `count` whole buttons, then the one the edge cuts through.
  for (let count = 1; count < widths.length; count += 1) {
    buttons += widths[count - 1];
    const next = widths[count];
    const low = (viewport - buttons - PEEK_MAX * next) / count;
    const high = (viewport - buttons - PEEK_MIN * next) / count;
    const gap = Math.min(Math.max(BASE_GAP, low), high);
    if (gap < 0 || gap > MAX_GAP) continue;
    // A tie goes to the layout with more whole buttons.
    if (Math.abs(gap - BASE_GAP) > distance + 1e-9) continue;
    distance = Math.abs(gap - BASE_GAP);
    best = { overflows: true, gap, peek: viewport - buttons - count * gap };
  }
  return best;
}

/** Where to scroll so a tapped button that is cut off clears the fade.
 *  `null` when enough of it shows for the tap to fire. */
export function revealOffset(
  start: number,
  width: number,
  offset: number,
  viewport: number,
  maxOffset: number,
): number | null {
  if (viewport <= 0) return null;
  const before = Math.max(0, offset - start);
  const after = Math.max(0, start + width - offset - viewport);
  if (before + after <= width * TAP_SLACK) return null;
  const target = before > 0 ? start - FADE_WIDTH : start + width + FADE_WIDTH - viewport;
  return Math.min(Math.max(0, target), Math.max(0, maxOffset));
}

/** The strip's `mask-image`. Each ramp stops at half a narrow strip, so
 *  the two never cross. */
export function fadeMask(edges: FadeEdges): string {
  if (edges === "none") return "none";
  const steps = FADE_ALPHAS.length - 1;
  const ramp = FADE_ALPHAS.map((alpha, i) => ({
    color: `rgb(0 0 0 / ${alpha})`,
    at: `min(${(FADE_WIDTH * i) / steps}px, ${(50 * i) / steps}%)`,
  }));
  const start = edges === "end" ? ["black 0%"] : ramp.map(({ color, at }) => `${color} ${at}`);
  const end =
    edges === "start"
      ? ["black 100%"]
      : ramp.map(({ color, at }) => `${color} calc(100% - ${at})`).reverse();
  return `linear-gradient(to right, ${[...start, ...end].join(", ")})`;
}
