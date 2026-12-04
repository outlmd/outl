/**
 * Which node a point in world space lands on.
 *
 * Not `Quadtree.find`: that returns the nearest *centre*, which can be a
 * small leaf whose circle misses the point while a larger hub's circle
 * contains it. Every centre close enough to reach the point is checked
 * against its own radius, and the nearest one that contains it wins.
 */

import type { Quadtree, QuadtreeLeaf } from "d3-quadtree";

export function nodeAt(
  tree: Quadtree<number>,
  xy: Float32Array,
  radii: Float32Array,
  maxRadius: number,
  wx: number,
  wy: number,
  slop: number,
): number | null {
  const reach = maxRadius + slop;
  let best: number | null = null;
  let bestD = Infinity;
  tree.visit((node, x0, y0, x1, y1) => {
    if ("data" in node) {
      for (let leaf: QuadtreeLeaf<number> | undefined = node; leaf; leaf = leaf.next) {
        const i = leaf.data;
        const d = Math.hypot(xy[2 * i]! - wx, xy[2 * i + 1]! - wy);
        if (d <= radii[i]! + slop && d < bestD) {
          best = i;
          bestD = d;
        }
      }
    }
    // Skip a quadrant no circle in it could reach the point from.
    return x0 > wx + reach || x1 < wx - reach || y0 > wy + reach || y1 < wy - reach;
  });
  return best;
}
