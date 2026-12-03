import { describe, expect, it } from "vitest";

import {
  IDENTITY,
  MAX_SCALE,
  MIN_SCALE,
  clampScale,
  pan,
  pinch,
  settle,
  toggleZoom,
} from "./pinch-zoom";

describe("pinch-zoom math", () => {
  it("clamps scale between MIN_SCALE and MAX_SCALE", () => {
    expect(clampScale(0.2)).toBe(MIN_SCALE);
    expect(clampScale(2)).toBe(2);
    expect(clampScale(50)).toBe(MAX_SCALE);
  });

  it("scales by the ratio of finger distances", () => {
    const next = pinch(IDENTITY, [{ x: -10, y: 0 }, { x: 10, y: 0 }], [
      { x: -20, y: 0 },
      { x: 20, y: 0 },
    ]);
    expect(next.scale).toBe(2);
  });

  it("keeps the point between the fingers under the fingers", () => {
    // Fingers start around (50, 0) and spread to twice the distance.
    const next = pinch(IDENTITY, [{ x: 40, y: 0 }, { x: 60, y: 0 }], [
      { x: 30, y: 0 },
      { x: 70, y: 0 },
    ]);
    // Content point 50 now draws at x + scale * 50, which must still be 50.
    expect(next.x + next.scale * 50).toBeCloseTo(50);
    expect(next.y).toBeCloseTo(0);
  });

  it("follows the fingers' midpoint when they move together", () => {
    const next = pinch(IDENTITY, [{ x: 0, y: 0 }, { x: 10, y: 0 }], [
      { x: 0, y: 30 },
      { x: 10, y: 30 },
    ]);
    expect(next.scale).toBe(1);
    expect(next.y).toBeCloseTo(30);
  });

  it("does not divide by zero when two fingers land on one point", () => {
    const start = [{ x: 5, y: 5 }, { x: 5, y: 5 }] as const;
    const next = pinch(IDENTITY, start, [{ x: 0, y: 0 }, { x: 10, y: 10 }]);
    expect(Number.isFinite(next.scale)).toBe(true);
  });

  it("pans only while zoomed in", () => {
    expect(pan(IDENTITY, { x: 0, y: 0 }, { x: 40, y: 10 })).toEqual(IDENTITY);
    const zoomed = { scale: 2, x: 0, y: 0 };
    expect(pan(zoomed, { x: 0, y: 0 }, { x: 40, y: 10 })).toEqual({
      scale: 2,
      x: 40,
      y: 10,
    });
  });

  it("settles back to the identity once pinched out to 1x", () => {
    expect(settle({ scale: 1, x: 30, y: -8 })).toEqual(IDENTITY);
    const zoomed = { scale: 2, x: 30, y: -8 };
    expect(settle(zoomed)).toEqual(zoomed);
  });

  it("double tap zooms in around the tapped point, and back out", () => {
    const zoomed = toggleZoom(IDENTITY, { x: 20, y: -10 });
    expect(zoomed.scale).toBeGreaterThan(1);
    expect(zoomed.x + zoomed.scale * 20).toBeCloseTo(20);
    expect(zoomed.y + zoomed.scale * -10).toBeCloseTo(-10);
    expect(toggleZoom(zoomed, { x: 0, y: 0 })).toEqual(IDENTITY);
  });
});
