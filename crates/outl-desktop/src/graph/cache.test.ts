import { beforeEach, describe, expect, it } from "vitest";

import { clearLayoutCache, MAX_SCOPES, recallPositions, rememberPositions } from "./cache";

describe("layout position cache", () => {
  beforeEach(() => clearLayoutCache());

  it("recalls remembered positions by slug, NaN for strangers", () => {
    rememberPositions("global", ["a", "b"], new Float32Array([1, 2, 3, 4]));
    const seed = recallPositions("global", ["b", "new", "a"]);
    expect(seed).not.toBeNull();
    expect(Array.from(seed!.slice(0, 2))).toEqual([3, 4]);
    expect(Number.isNaN(seed![2])).toBe(true);
    expect(Number.isNaN(seed![3])).toBe(true);
    expect(Array.from(seed!.slice(4))).toEqual([1, 2]);
  });

  it("returns null when nothing is known for the scope", () => {
    rememberPositions("global", ["a"], new Float32Array([1, 2]));
    expect(recallPositions("local:a:1", ["a"])).toBeNull();
    expect(recallPositions("global", ["zzz"])).toBeNull();
  });

  it("drops the oldest scope past the cap", () => {
    for (let s = 0; s <= MAX_SCOPES; s++) {
      rememberPositions(`local:${s}:1`, ["a"], new Float32Array([s, s]));
    }
    expect(recallPositions("local:0:1", ["a"])).toBeNull();
    expect(recallPositions(`local:${MAX_SCOPES}:1`, ["a"])).not.toBeNull();
  });

  it("skips non-finite positions", () => {
    rememberPositions("global", ["a"], new Float32Array([Number.NaN, 1]));
    expect(recallPositions("global", ["a"])).toBeNull();
  });
});
