/**
 * Where each node sat the last time a graph was laid out, kept in memory
 * for the life of the window.
 *
 * Reopening the graph seeds the simulation from here and starts it cool,
 * so the first frame is already the familiar picture instead of a fresh
 * explosion. Keyed by scope (`global`, or the local graph's focus and
 * depth) because a local graph laid out on global coordinates would sit
 * in a corner of a huge, empty plane.
 *
 * Not persisted: positions across launches are out of v1, and a stale
 * layout is only ever a starting point the physics corrects.
 */

/** Scopes kept before the oldest is dropped. */
export const MAX_SCOPES = 16;

const scopes = new Map<string, Map<string, [number, number]>>();

export function rememberPositions(scope: string, slugs: readonly string[], xy: Float32Array) {
  const table = new Map<string, [number, number]>();
  for (let i = 0; i < slugs.length; i++) {
    const x = xy[2 * i];
    const y = xy[2 * i + 1];
    if (x === undefined || y === undefined) break;
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    table.set(slugs[i]!, [x, y]);
  }
  scopes.delete(scope);
  scopes.set(scope, table);
  while (scopes.size > MAX_SCOPES) {
    const oldest = scopes.keys().next().value;
    if (oldest === undefined) break;
    scopes.delete(oldest);
  }
}

/** Flat `[x, y]` per slug with `NaN` where unknown, or `null` when the
 *  scope knows none of them. */
export function recallPositions(scope: string, slugs: readonly string[]): Float32Array | null {
  const table = scopes.get(scope);
  if (!table) return null;
  const seed = new Float32Array(slugs.length * 2).fill(Number.NaN);
  let known = 0;
  for (let i = 0; i < slugs.length; i++) {
    const p = table.get(slugs[i]!);
    if (!p) continue;
    seed[2 * i] = p[0];
    seed[2 * i + 1] = p[1];
    known += 1;
  }
  return known > 0 ? seed : null;
}

export function clearLayoutCache() {
  scopes.clear();
}
