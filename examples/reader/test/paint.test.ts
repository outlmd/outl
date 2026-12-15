import { describe, expect, test } from "bun:test";
import { paintParagraph, paintSegments, segsText, type Seg } from "../src/paint";

/** The text a painted fragment shows: tags dropped, entities decoded. */
function textOf(html: string): string {
  return html
    .replace(/<[^>]*>/g, "")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, "&");
}

describe("paintParagraph", () => {
  test("a mark without a range covers the whole paragraph", () => {
    expect(paintParagraph("Hello", [{ id: "b1" }])).toBe('<mark data-h="b1">Hello</mark>');
  });

  test("a range wraps just those characters", () => {
    expect(paintParagraph("Hello world", [{ id: "b1", start: 6, end: 11 }])).toBe(
      'Hello <mark data-h="b1">world</mark>',
    );
  });

  test("no marks leaves the text alone, escaped", () => {
    expect(paintParagraph("a < b & c")).toBe("a &lt; b &amp; c");
  });

  test("offsets are clamped to the paragraph", () => {
    expect(paintParagraph("abc", [{ id: "x", start: -5, end: 99 }])).toBe('<mark data-h="x">abc</mark>');
    expect(paintParagraph("abc", [{ id: "x", start: 1, end: 99 }])).toBe('a<mark data-h="x">bc</mark>');
  });

  test("an empty, inverted or out-of-range mark paints nothing and does not throw", () => {
    for (const m of [
      { id: "x", start: 2, end: 2 },
      { id: "x", start: 3, end: 1 },
      { id: "x", start: 50, end: 60 },
      { id: "x", start: Number.NaN, end: Number.NaN },
    ]) {
      const html = paintParagraph("abc", [m]);
      expect(textOf(html)).toBe("abc");
    }
    expect(paintParagraph("", [{ id: "x" }])).toBe("");
    expect(paintParagraph("abc", [{ id: "x", start: 0, end: Number.POSITIVE_INFINITY }])).toBe(
      '<mark data-h="x">abc</mark>',
    );
  });

  test("overlap: the earlier mark owns the shared characters, whatever the order of arrival", () => {
    const a = { id: "A", start: 0, end: 5 };
    const b = { id: "B", start: 3, end: 8 };
    expect(paintParagraph("abcdefghij", [a, b])).toBe(
      '<mark data-h="A">abcde</mark><mark data-h="B">fgh</mark>ij',
    );
    expect(paintParagraph("abcdefghij", [b, a])).toBe(
      '<mark data-h="A">abc</mark><mark data-h="B">defgh</mark>ij',
    );
  });

  test("a whole-paragraph mark that comes first hides a nested range, a nested one first splits it", () => {
    expect(paintParagraph("abcdef", [{ id: "W" }, { id: "N", start: 1, end: 3 }])).toBe('<mark data-h="W">abcdef</mark>');
    expect(paintParagraph("abcdef", [{ id: "N", start: 1, end: 3 }, { id: "W" }])).toBe(
      '<mark data-h="W">a</mark><mark data-h="N">bc</mark><mark data-h="W">def</mark>',
    );
  });

  test("a hostile block id cannot leave the attribute", () => {
    const html = paintParagraph("abc", [{ id: '"><script>alert(1)</script>' }]);
    expect(html).not.toContain("<script");
    expect(html).not.toContain('"><');
    expect(html).toContain("&quot;&gt;&lt;script&gt;");
    expect(textOf(html)).toBe("abc");
  });

  test("characters outside the BMP count as two units, like the DOM does", () => {
    const text = "a😀b";
    expect(text.length).toBe(4);
    expect(paintParagraph(text, [{ id: "x", start: 3, end: 4 }])).toBe('a😀<mark data-h="x">b</mark>');
  });
});

describe("paintSegments", () => {
  const segs: Seg[] = [
    { text: "foo ", tags: [] },
    { text: "bar", tags: ["strong"] },
    { text: " baz", tags: [] },
  ];

  test("marks go inside the wrappers, so the tags stay balanced", () => {
    const html = paintSegments(segs, [{ id: "h", start: 2, end: 9 }]);
    expect(html).toBe(
      'fo<mark data-h="h">o </mark><strong><mark data-h="h">bar</mark></strong><mark data-h="h"> b</mark>az',
    );
    expect(textOf(html)).toBe(segsText(segs));
  });

  test("wrappers render in order, outermost first, and links never become anchors", () => {
    const html = paintSegments([{ text: "x", tags: ["link", "em"] }]);
    expect(html).toBe('<span class="link"><em>x</em></span>');
    expect(html).not.toContain("<a");
  });

  test("the text never changes, whatever the marks are", () => {
    const text = segsText(segs);
    for (let s = -2; s < 14; s++) {
      for (let e = -2; e < 16; e++) {
        const html = paintSegments(segs, [{ id: "a", start: s, end: e }, { id: "b" }]);
        expect(textOf(html)).toBe(text);
      }
    }
  });
});
