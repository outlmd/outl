import { describe, expect, test } from "bun:test";
import { inlineSegs, renderMarkdown } from "../src/markdown";

/** Re-derive each counted paragraph's text from the html alone, the way a DOM `textContent` would. */
function derived(html: string): Map<number, string> {
  const out = new Map<number, string>();
  const re = /<(p|h[1-6]|li|pre|figure) data-i="(\d+)"[^>]*>([\s\S]*?)<\/\1>/g;
  for (const m of html.matchAll(re)) {
    const text = m[3]
      .replace(/<[^>]*>/g, "")
      .replace(/&lt;/g, "<")
      .replace(/&gt;/g, ">")
      .replace(/&quot;/g, '"')
      .replace(/&#39;/g, "'")
      .replace(/&amp;/g, "&");
    out.set(Number(m[2]), text);
  }
  return out;
}

function expectContract(md: string, marks?: Parameters<typeof renderMarkdown>[1]): void {
  const { html, paragraphs } = renderMarkdown(md, marks);
  const ids = [...html.matchAll(/data-i="(\d+)"/g)].map((m) => Number(m[1]));
  expect(ids).toEqual(paragraphs.map((_, i) => i));
  const text = derived(html);
  expect(text.size).toBe(paragraphs.length);
  paragraphs.forEach((p, i) => expect(text.get(i)).toBe(p));
}

const ARTICLE = `# Title with *style*

First paragraph with **bold**, _italic_, \`code <b>\` and a [link](https://example.com/a?b=1&c=2).
It continues on a second line.

> A quoted thought
> over two lines
>
> and a second quoted paragraph

- one
- two with \`x\`
  - nested a
  - nested b
- three

3. third
4. fourth

\`\`\`js
const a = "<tag>" && b;

    indented inside
\`\`\`

---

![A chart of things](https://example.com/chart.png)

Text with an inline ![icon](https://e.x/i.png) image and ~~strike~~.

| a | b |
|---|---|
| 1 | 2 |

    indented code block
    second line

Emoji 😀 and accents: café 中文.
`;

describe("escaping", () => {
  test("raw html never survives", () => {
    const { html } = renderMarkdown("<script>alert(1)</script>\n\nhi <img src=x onerror=alert(1)> there");
    expect(html).not.toContain("<script");
    expect(html).not.toContain("<img");
    expect(html).toContain("&lt;script&gt;");
    expect(html).toContain("&lt;img src=x onerror=alert(1)&gt;");
  });

  test("quotes inside text cannot break out of an attribute", () => {
    const { html } = renderMarkdown('**" onmouseover="alert(1)** and [a" onclick="x](http://e.x)');
    expect(html).not.toMatch(/<[^>]*onmouseover/);
    expect(html).not.toMatch(/<[^>]*onclick/);
    expect(html).not.toContain('"alert');
  });

  test("a link is never an anchor, whatever its scheme", () => {
    const { html, paragraphs } = renderMarkdown(
      "[click](javascript:alert(1)) [x](data:text/html,<b>) [ok](https://example.com) [v](vbscript:x)",
    );
    expect(html).not.toContain("href");
    expect(html).not.toContain("<a ");
    expect(html).not.toContain("javascript:");
    expect(html).toContain('<span class="link">click</span>');
    expect(paragraphs[0]).toBe("click x ok v");
  });

  test("an image is a placeholder with its alt text, never an img or a remote url", () => {
    const { html, paragraphs } = renderMarkdown("![A chart](https://example.com/chart.png)");
    expect(html).toBe('<figure data-i="0" class="img">A chart</figure>');
    expect(html).not.toContain("<img");
    expect(html).not.toContain("example.com");
    expect(paragraphs).toEqual(["A chart"]);
    expect(renderMarkdown("![](https://e.x/a.png)").paragraphs).toEqual(["image"]);
  });

  test("an inline image stays in its paragraph as a quiet span", () => {
    const { html, paragraphs } = renderMarkdown("see ![the icon](http://e.x/i.png) here");
    expect(html).toContain('<span class="img">the icon</span>');
    expect(paragraphs).toEqual(["see the icon here"]);
  });

  test("code is escaped too", () => {
    const { html } = renderMarkdown("```\n<script>x</script>\n```\n\n`<b>`");
    expect(html).not.toContain("<script");
    expect(html).not.toContain("<b>");
  });
});

describe("structure", () => {
  test("headings, lists, quotes, code, rules", () => {
    const { html } = renderMarkdown(ARTICLE);
    expect(html).toContain('<h1 data-i="0">Title with <em>style</em></h1>');
    expect(html).toContain("<strong>bold</strong>");
    expect(html).toContain("<em>italic</em>");
    expect(html).toContain("<code>code &lt;b&gt;</code>");
    expect(html).toContain("<blockquote>");
    expect(html).toContain("<hr>");
    expect(html).toContain("<del>strike</del>");
    expect(html).toContain("<pre");
  });

  test("a list is flat: nesting is a depth, and no counted element holds another", () => {
    const { html, paragraphs } = renderMarkdown("- a\n  - b\n    - c\n- d\n");
    expect(paragraphs).toEqual(["a", "b", "c", "d"]);
    expect(html.match(/--d:(\d)/g)).toEqual(["--d:0", "--d:1", "--d:2", "--d:0"]);
    expect(html.match(/<ul>/g)?.length).toBe(1);
  });

  test("an ordered list keeps its numbers", () => {
    const { html } = renderMarkdown("3. three\n4. four");
    expect(html).toContain('value="3"');
    expect(html).toContain('value="4"');
    expect(html).toContain("<ol>");
  });

  test("blockquote lines make paragraphs, the quote itself is not counted", () => {
    const { html, paragraphs } = renderMarkdown("> one\n> two\n>\n> three");
    expect(paragraphs).toEqual(["one two", "three"]);
    expect(html.startsWith("<blockquote>")).toBe(true);
    expect(html).not.toMatch(/<blockquote data-i/);
  });

  test("a code block keeps its lines and blank lines", () => {
    const { paragraphs } = renderMarkdown("```\na\n\n  b\n```");
    expect(paragraphs).toEqual(["a\n\n  b"]);
  });

  test("snake_case and a lone star are text, not emphasis", () => {
    expect(renderMarkdown("some_snake_case_name and 2 * 3 * 4").html).not.toContain("<em>");
    expect(inlineSegs("a ** b").map((s) => s.text).join("")).toBe("a ** b");
  });

  test("triple stars are bold and italic", () => {
    const { html } = renderMarkdown("***both***");
    expect(html).toContain("<strong><em>both</em></strong>");
  });

  test("backslash escapes give the literal character", () => {
    expect(renderMarkdown("\\*not em\\* and \\[x\\]").paragraphs).toEqual(["*not em* and [x]"]);
  });
});

describe("the data-i contract", () => {
  test("paragraphs[N] is exactly the text of the element with data-i=N", () => {
    expectContract(ARTICLE);
    const { paragraphs } = renderMarkdown(ARTICLE);
    expect(paragraphs.length).toBeGreaterThan(14);
    expect(paragraphs).toContain("Emoji 😀 and accents: café 中文.");
  });

  test("painting highlights does not change the text of any paragraph", () => {
    const marks = new Map([
      [1, [{ id: "a", start: 5, end: 40 }]],
      [3, [{ id: "b" }]],
      [8, [{ id: "c", start: 0, end: 3 }, { id: "d", start: 2, end: 99 }]],
    ]);
    expectContract(ARTICLE, marks);
    const { html } = renderMarkdown(ARTICLE, marks);
    expect(html).toContain('data-h="a"');
    expect(html).toContain('data-h="d"');
  });

  test("offsets are UTF-16 code units", () => {
    const { paragraphs } = renderMarkdown("😀😀 end");
    expect(paragraphs[0].length).toBe(8);
  });

  test("an empty or whitespace document has no paragraphs", () => {
    expect(renderMarkdown("")).toEqual({ html: "", paragraphs: [], titleDropped: false });
    expect(renderMarkdown("\n\n   \n").paragraphs).toEqual([]);
  });

  test("CRLF input renders like LF", () => {
    expect(renderMarkdown("a\r\nb\r\n\r\nc").paragraphs).toEqual(["a b", "c"]);
  });
});

describe("junk input", () => {
  const junk = [
    "*", "**", "***", "_", "__", "~~", "`", "```", "[", "]", "[]()", "[a](", "![", "![a](", "![a]()", "\\", "> ", ">>>>>>>", "- ", "1.", "#", "######## x",
    "|", "| |", "|---|", "    ", "\t\t", "\0\u0001 ", "[[[[[[[[[[[[[[a]]]]]]]]]]]]]](x)", "*a *b *c *d _e _f", "`a``b```c````",
    "<<<>>>&&&\"'",
  ];

  test("never throws and always keeps the contract", () => {
    for (const j of junk) {
      expect(() => renderMarkdown(j)).not.toThrow();
      expectContract(j);
      expectContract(`${j}\n\ntext ${j} more\n${j}\n`);
    }
  });

  test("non-string input does not throw", () => {
    expect(() => renderMarkdown(undefined as unknown as string)).not.toThrow();
    expect(() => renderMarkdown(null as unknown as string)).not.toThrow();
  });

  test("deep nesting is bounded", () => {
    expectContract(`${"> ".repeat(50)}deep`);
    expectContract(`${"*a ".repeat(200)}${"b* ".repeat(200)}`);
    expectContract(`${"[".repeat(500)}x${"](y)".repeat(500)}`);
  });

  test("large input comes back whole", () => {
    const big = Array.from({ length: 20_000 }, (_, i) => `Line ${i} with *star* and [l](u).`).join("\n\n");
    const { paragraphs } = renderMarkdown(big);
    expect(paragraphs.length).toBe(20_000);
    expect(paragraphs[19_999]).toBe("Line 19999 with star and l.");
    const one = renderMarkdown("*a ".repeat(100_000));
    expect(one.paragraphs.length).toBe(1);
  });
});

describe("leading title", () => {
  const T = "What a Good Index Card Remembers";
  const md = `# ${T}\n\nBody`;

  test("a first heading that repeats the title is dropped but still takes index 0", () => {
    const r = renderMarkdown(md, undefined, { title: "what a good  index card remembers." });
    expect(r.html).not.toContain("<h1");
    expect(r.html).toBe('<p data-i="1">Body</p>');
    expect(r.paragraphs).toEqual(["", "Body"]);
    expect(r.titleDropped).toBe(true);
  });

  test("inline markup in the heading still matches", () => {
    expect(renderMarkdown("# What a *Good* Card\n\nx", undefined, { title: "What a Good Card" }).titleDropped).toBe(true);
  });

  test("a different first heading is kept", () => {
    const r = renderMarkdown("# Introduction\n\nBody", undefined, { title: T });
    expect(r.html).toContain('<h1 data-i="0">Introduction</h1>');
    expect(r.titleDropped).toBe(false);
  });

  test("only the first block counts, and only a heading", () => {
    expect(renderMarkdown(`Intro\n\n# ${T}`, undefined, { title: T }).titleDropped).toBe(false);
    expect(renderMarkdown(T, undefined, { title: T }).titleDropped).toBe(false);
  });

  test("no title, or a blank one, drops nothing and leaves the output unchanged", () => {
    const plain = renderMarkdown(md);
    expect(plain.html).toContain('<h1 data-i="0">');
    expect(renderMarkdown(md, undefined, { title: "" }).titleDropped).toBe(false);
    expect(renderMarkdown("# !\n\nx", undefined, { title: "?" }).titleDropped).toBe(false);
    expect(renderMarkdown(md, undefined, { title: "x" }).html).toBe(plain.html);
  });

  test("indexes after the dropped title match the render without a title", () => {
    const body = "# T\n\none\n\n- two\n\nthree";
    const a = renderMarkdown(body);
    const b = renderMarkdown(body, undefined, { title: "T" });
    expect(b.paragraphs.slice(1)).toEqual(a.paragraphs.slice(1));
    expect(b.html).toBe(a.html.replace(/^<h1 data-i="0">T<\/h1>/, ""));
  });
});
