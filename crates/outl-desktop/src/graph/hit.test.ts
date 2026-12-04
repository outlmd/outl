import { quadtree } from "d3-quadtree";
import { describe, expect, it } from "vitest";

import { nodeAt } from "./hit";

function scene(points: Array<[number, number, number]>) {
  const xy = Float32Array.from(points.flatMap(([x, y]) => [x, y]));
  const radii = Float32Array.from(points.map(([, , r]) => r));
  const tree = quadtree<number>()
    .x((i) => xy[2 * i]!)
    .y((i) => xy[2 * i + 1]!)
    .addAll(points.map((_, i) => i));
  const at = (x: number, y: number, slop = 0) => nodeAt(tree, xy, radii, Math.max(...radii), x, y, slop);
  return at;
}

describe("nodeAt", () => {
  it("hits a large hub even when a small leaf's centre is nearer", () => {
    // Hub r=35 at 0, leaf r=4.6 at 60, pointer at 31: the leaf's centre
    // is 29 away (outside its circle), the hub's 31 (inside).
    const at = scene([
      [0, 0, 35],
      [60, 0, 4.6],
    ]);
    expect(at(31, 0)).toBe(0);
  });

  it("prefers the nearest centre among circles that contain the point", () => {
    const at = scene([
      [0, 0, 35],
      [20, 0, 10],
    ]);
    expect(at(18, 0)).toBe(1);
    expect(at(-10, 0)).toBe(0);
  });

  it("misses empty space and honours the slop", () => {
    const at = scene([
      [0, 0, 5],
      [100, 100, 5],
    ]);
    expect(at(50, 50)).toBeNull();
    expect(at(7, 0)).toBeNull();
    expect(at(7, 0, 3)).toBe(0);
  });
});
