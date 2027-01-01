/**
 * Layout maths of the keyboard toolbar's scrolling strip. When the row
 * overflows, the gap widens until a whole number of buttons fills the
 * strip, so a mask hiding the outer half of the edge button leaves half
 * a glyph peeking at every rest position.
 *
 * Mirrored by `OutlKit/Toolbar/ToolbarStrip.swift`. Both read
 * `toolbar-strip-cases.json`.
 */

export const MIN_GAP = 4;

export type FadeEdges = "none" | "start" | "end" | "both";

export interface StripLayout {
  overflows: boolean;
  /** Space between buttons, in px. */
  gap: number;
  /** How much of the edge button the mask hides. 0 when unknown. */
  cut: number;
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
    widths.reduce((sum, width) => sum + width, 0) + MIN_GAP * Math.max(0, widths.length - 1);
  if (viewport <= 0 || natural <= viewport + 1) {
    return { overflows: false, gap: MIN_GAP, cut: 0 };
  }
  let count = 0;
  let buttons = 0;
  for (const width of widths) {
    if (buttons + width + MIN_GAP * count > viewport) break;
    buttons += width;
    count += 1;
  }
  if (count < 2) return { overflows: true, gap: MIN_GAP, cut: 0 };
  return {
    overflows: true,
    gap: (viewport - buttons) / (count - 1),
    cut: widths[count - 1] / 2,
  };
}
