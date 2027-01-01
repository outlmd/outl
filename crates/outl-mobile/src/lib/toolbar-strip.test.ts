import { describe, expect, it } from "vitest";

import cases from "./toolbar-strip-cases.json";
import {
  BASE_GAP,
  FADE_ALPHAS,
  FADE_WIDTH,
  fadeEdges,
  fadeMask,
  revealOffset,
  stripLayout,
} from "./toolbar-strip";

describe("stripLayout", () => {
  it.each(cases.layouts)("$name", ({ widths, viewport, overflows, gap, peek }) => {
    const layout = stripLayout(widths, viewport);
    expect(layout.overflows).toBe(overflows);
    expect(layout.gap).toBeCloseTo(gap, 6);
    expect(layout.peek).toBeCloseTo(peek, 6);
  });

  it("cuts through a button at the start and the end, at any width", () => {
    const wrong: string[] = [];
    for (let viewport = 192; viewport <= 1200; viewport += 1) {
      for (let count = 1; count <= 30; count += 1) {
        const { overflows, gap, peek } = stripLayout(Array<number>(count).fill(40), viewport);
        if (!overflows) {
          if (gap !== BASE_GAP) wrong.push(`${viewport}/${count}: gap ${gap}`);
          continue;
        }
        // Equal buttons mirror the same peek at the end of the scroll.
        const pitch = 40 + gap;
        const max = count * pitch - gap - viewport;
        const atEnd = (Math.floor(max / pitch) + 1) * pitch - gap - max;
        const ok =
          gap >= 0 &&
          gap <= 8 &&
          peek >= 22 - 1e-6 &&
          peek <= 30 + 1e-6 &&
          Math.abs(atEnd - peek) < 1e-6;
        if (!ok) wrong.push(`${viewport}/${count}: gap ${gap}, peek ${peek}, end ${atEnd}`);
      }
    }
    expect(wrong).toEqual([]);
  });
});

describe("revealOffset", () => {
  it.each(cases.reveals)("$name", ({ start, width, offset, viewport, maxOffset, target }) => {
    expect(revealOffset(start, width, offset, viewport, maxOffset)).toBe(target);
  });
});

describe("fadeMask", () => {
  it("matches the ramp the native bar reads", () => {
    expect({ width: FADE_WIDTH, alphas: FADE_ALPHAS }).toEqual(cases.fade);
  });

  it("never puts two alphas on one stop", () => {
    expect(fadeMask("none")).toBe("none");
    for (const edges of ["start", "end", "both"] as const) {
      const stops = fadeMask(edges).match(
        /(black|rgb\([^)]*\)) (calc\([^)]*\)\)|min\([^)]*\)|\d+%)/g,
      )!;
      const positions = stops.map((stop) => stop.replace(/^(black|rgb\([^)]*\)) /, ""));
      expect(stops).toHaveLength(edges === "both" ? 10 : 6);
      expect(new Set(positions).size).toBe(positions.length);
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
