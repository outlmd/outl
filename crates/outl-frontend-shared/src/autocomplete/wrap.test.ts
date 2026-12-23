import { describe, expect, it } from "vitest";

import { wrapRange, wrapSelectionWithTyped } from "./index";

/** Type `typed` over the selection, `times` in a row. */
function type(value: string, inner: string, typed: string, times = 1) {
  const start = value.indexOf(inner);
  let out = { value, start, end: start + inner.length };
  for (let i = 0; i < times; i++) {
    const next = wrapSelectionWithTyped(out.value, out.start, out.end, typed);
    if (!next) throw new Error(`${typed} did not wrap`);
    out = next;
  }
  expect(out.value.slice(out.start, out.end)).toBe(inner);
  return out.value;
}

describe("wrapSelectionWithTyped", () => {
  it.each([
    ["*", "*some text*", "**some text**"],
    ["_", "_some text_", "__some text__"],
    ["~", "~some text~", "~~some text~~"],
    ["`", "`some text`", "``some text``"],
    ["[", "[some text]", "[[some text]]"],
  ])("wraps with %s, once and twice", (typed, once, twice) => {
    expect(type("some text", "some text", typed)).toBe(once);
    expect(type("some text", "some text", typed, 2)).toBe(twice);
  });

  it("wraps a selection in the middle of a block", () => {
    expect(wrapSelectionWithTyped("see the docs now", 8, 12, "*")).toEqual({
      value: "see the *docs* now",
      start: 9,
      end: 13,
    });
  });

  it("wraps across a line break and around an emoji", () => {
    expect(type("a\nb", "a\nb", "*")).toBe("*a\nb*");
    expect(type("x 🎉 y", "🎉", "[", 2)).toBe("x [[🎉]] y");
  });

  it.each(["a", " ", "]", ")", "(", "{", "**", "", "constructor"])(
    "leaves %j to the default behaviour",
    (typed) => {
      expect(wrapSelectionWithTyped("some text", 0, 4, typed)).toBeNull();
    },
  );

  it("ignores an empty selection", () => {
    expect(wrapSelectionWithTyped("some text", 4, 4, "*")).toBeNull();
  });
});

describe("wrapRange", () => {
  it("collapses between the delimiters on an empty range", () => {
    expect(wrapRange("ab", 1, 1, "**", "**")).toEqual({
      value: "a****b",
      start: 3,
      end: 3,
    });
  });
});
