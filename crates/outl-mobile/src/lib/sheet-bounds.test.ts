import { describe, expect, it } from "vitest";

import { keyboardAwareMaxHeight } from "./sheet-bounds";

describe("keyboardAwareMaxHeight", () => {
  it("is the plain share of the screen while the keyboard is down", () => {
    expect(keyboardAwareMaxHeight(0)).toBe(
      "min(calc(80dvh + 0px), calc(100dvh - var(--safe-area-inset-top) - 12px))",
    );
  });

  it("grows by the keyboard so the padding it pays does not eat the rows", () => {
    // The card pads its bottom by the keyboard inset, and that padding
    // sits inside the max-height. Adding it back keeps the visible part
    // the same share of the screen the sheet had before the keyboard.
    expect(keyboardAwareMaxHeight(336)).toContain("calc(80dvh + 336px)");
  });

  it("never lets the card's top pass the status bar", () => {
    // With a landscape keyboard the share plus the inset is taller than
    // the screen, so the second arm is the one that holds.
    expect(keyboardAwareMaxHeight(336)).toContain(
      "calc(100dvh - var(--safe-area-inset-top) - 12px)",
    );
  });

  it("takes the sheet's own share", () => {
    expect(keyboardAwareMaxHeight(10, 85)).toContain("calc(85dvh + 10px)");
  });

  it("reads a negative, fractional or non-finite inset as a whole pixel count", () => {
    expect(keyboardAwareMaxHeight(-40)).toContain("+ 0px");
    expect(keyboardAwareMaxHeight(12.6)).toContain("+ 13px");
    expect(keyboardAwareMaxHeight(Number.NaN)).toContain("+ 0px");
  });
});
