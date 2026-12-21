import { describe, expect, it } from "vitest";

import { MAX_PLUGIN_OVERLAYS, keepNewest } from "./overlays";

describe("keepNewest", () => {
  it("allows three live overlays and evicts the oldest first", () => {
    expect(MAX_PLUGIN_OVERLAYS).toBe(3);
    let live: number[] = [];
    for (let i = 1; i <= 10; i++) live = keepNewest([...live, i]);
    expect(live).toEqual([8, 9, 10]);
  });

  it("leaves a short list alone", () => {
    expect(keepNewest([1, 2])).toEqual([1, 2]);
  });
});
