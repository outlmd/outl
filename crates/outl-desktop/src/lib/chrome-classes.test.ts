import { describe, expect, it } from "vitest";

import { POPUP_SHELL_CLASS, filterChipClass } from "./chrome-classes";

describe("chrome classes", () => {
  it("chip_and_popup_classes_use_palette_tokens_only", () => {
    const all = [
      filterChipClass("off"),
      filterChipClass("on"),
      filterChipClass("exclude"),
      POPUP_SHELL_CLASS,
    ].join(" ");
    expect(all).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
    expect(all).not.toContain("rgb(");
    expect(all).not.toContain("destructive");
  });

  it("the_three_states_are_three_different_classes", () => {
    const set = new Set([
      filterChipClass("off"),
      filterChipClass("on"),
      filterChipClass("exclude"),
    ]);
    expect(set.size).toBe(3);
  });
});
