import { describe, expect, it } from "vitest";

import cases from "./toolbar-strip-cases.json";
import { fadeEdges, MIN_GAP, stripLayout } from "./toolbar-strip";

describe("stripLayout", () => {
  it.each(cases)("$name", ({ widths, viewport, overflows, gap, cut }) => {
    const layout = stripLayout(widths, viewport);
    expect(layout.overflows).toBe(overflows);
    expect(layout.gap).toBeCloseTo(gap, 6);
    expect(layout.cut).toBe(cut);
  });

  it("cuts through a button centre at every rest position, at any width", () => {
    for (let viewport = 192; viewport <= 1200; viewport += 1) {
      for (let count = 1; count <= 30; count += 1) {
        const widths = Array<number>(count).fill(40);
        const { overflows, gap, cut } = stripLayout(widths, viewport);
        if (!overflows) {
          expect(gap).toBe(MIN_GAP);
          continue;
        }
        expect(gap).toBeGreaterThanOrEqual(MIN_GAP);
        const pitch = 40 + gap;
        const max = count * pitch - gap - viewport;
        const last = Math.round(max / pitch);
        // The last rest position is the end of the scroll.
        expect(last * pitch).toBeCloseTo(max, 6);
        for (let rest = 0; rest <= last; rest += 1) {
          const left = rest * pitch;
          // Both strip edges fall on a button edge, so hiding `cut`
          // from either side ends on that button's centre.
          const buttons = (left + viewport - cut - 20) / pitch;
          expect(buttons).toBeCloseTo(Math.round(buttons), 6);
          expect(cut).toBe(20);
        }
      }
    }
  });

  it("keeps the peek at the start with variable widths", () => {
    const widths = [40, 56, 40, 72, 40, 40, 64];
    for (let viewport = 140; viewport < 370; viewport += 1) {
      const { gap, cut } = stripLayout(widths, viewport);
      let edge = -gap;
      const ends = widths.map((width) => (edge += gap + width));
      const index = ends.findIndex((end) => Math.abs(end - viewport) < 1e-6);
      expect(index).toBeGreaterThan(0);
      expect(cut).toBe(widths[index] / 2);
    }
  });
});

describe("fadeEdges", () => {
  it("fades only the sides that hide content", () => {
    expect(fadeEdges(0, 200, 200)).toBe("none");
    expect(fadeEdges(0, 300, 200)).toBe("end");
    expect(fadeEdges(50, 300, 200)).toBe("both");
    expect(fadeEdges(100, 300, 200)).toBe("start");
  });

  it("ignores sub-pixel leftovers", () => {
    expect(fadeEdges(0.5, 200.5, 200)).toBe("none");
    expect(fadeEdges(99.4, 300, 200)).toBe("start");
  });
});
