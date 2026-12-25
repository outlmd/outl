import { describe, expect, test } from "bun:test";
import { cardTags, frontHtml, storedForm, stripCardTags, toHtml } from "../src/markup";

describe("card tags", () => {
  test("a tag is the whole name, in any case, with what follows the slash", () => {
    expect(cardTags("What is Rust? #card")).toEqual([""]);
    expect(cardTags("#Card/rust/async and #card")).toEqual(["rust/async", ""]);
    expect(cardTags("카드 #card/한국어/문법")).toEqual(["한국어/문법"]);
    for (const other of ["#cards", "#card-deck", "#flash/card", "card", "# card"]) {
      expect(cardTags(other)).toEqual([]);
    }
  });

  test("a tag inside code, a link, a page or a URL is not a tag", () => {
    for (const hidden of [
      "run `#card` now",
      "```sh\n#card\n```",
      "~~~\n#card",
      "[[About #card]]",
      "[text](https://x.dev/#card)",
      "https://x.dev/a#card",
      "[text](https://x.dev/Foo_(bar)#card)",
      "![alt #card](a.png)",
    ]) {
      expect(cardTags(hidden)).toEqual([]);
      expect(stripCardTags(hidden)).toBe(hidden);
    }
    expect(cardTags("`#card` is written as #card/meta")).toEqual(["meta"]);
  });

  test("stripping takes the card tags and leaves the other ones", () => {
    expect(stripCardTags("What is Rust? #card/rust")).toBe("What is Rust?");
    expect(stripCardTags("#card What is #rust?")).toBe("What is #rust?");
    expect(stripCardTags("one #card two")).toBe("one two");
    expect(stripCardTags("one #card\ntwo")).toBe("one\ntwo");
    expect(stripCardTags("#card")).toBe("");
  });
});

describe("html", () => {
  test("escapes what HTML would read and keeps line breaks", () => {
    expect(toHtml('a < b && "c" > d\nVec<T>')).toBe(
      "a &lt; b &amp;&amp; &quot;c&quot; &gt; d<br>Vec&lt;T&gt;",
    );
  });

  test("fenced code keeps its indentation and its neighbours", () => {
    expect(toHtml("Look:\n```rust\nfn main() {\n    a < b;\n}\n```\ndone")).toBe(
      "Look:<pre><code>fn main() {\n    a &lt; b;\n}</code></pre>done",
    );
    expect(toHtml("```\n```")).toBe("<pre><code></code></pre>");
    expect(toHtml("````\na\n````\nb")).toBe("<pre><code>a</code></pre>b");
    expect(toHtml("```md\n```js\nx\n```")).toBe("<pre><code>```js\nx</code></pre>");
    expect(toHtml("~~~\nopen ended")).toBe("<pre><code>open ended</code></pre>");
  });

  test("the stored form is what Anki hands back", () => {
    const decomposed = "한글 が".normalize("NFD");
    expect(decomposed).not.toBe("한글 が");
    expect(storedForm(`${decomposed}\u0007`)).toBe("한글 が");
  });
});

describe("long lines", () => {
  // Nothing interrupts a regex in the host. A scan that restarts at every
  // character takes minutes on these, far past the test timeout.
  const SIZE = 400_000;
  test.each(["QUJD", "[", "[[a", "![", "[a](", " ", " \t", "=", "==a ", "`", "a.", "#", "\n~~~"])(
    "%j over and over",
    (unit) => {
      const text = `Q${unit.repeat(SIZE / unit.length)}\n==x== #card/deck`;
      expect(cardTags(text).at(-1)).toBe("deck");
      expect(frontHtml(stripCardTags(text)).html.length).toBeGreaterThan(SIZE / 2);
    },
  );
});

describe("cloze", () => {
  const front = (text: string) => frontHtml(text).html;

  test("plain text is not a cloze", () => {
    for (const text of ["What is Rust?", "a == b and c == d", "`x ==y== z`", "{{query: x}}", "{{c1::open"]) {
      expect(frontHtml(text).cloze).toBe(false);
    }
  });

  test("a hand-written cloze keeps its number and its hint", () => {
    expect(frontHtml("{{c3::Paris::city}} is in {{c1::France}}")).toEqual({
      html: "{{c3::Paris::city}} is in {{c1::France}}",
      cloze: true,
    });
    expect(front("{{c1,2::both}}")).toBe("{{c1,2::both}}");
    expect(front("`let {{c1::x}} = 1`")).toBe("`let {{c1::x}} = 1`");
  });

  test("each highlight gets its own number, in order", () => {
    expect(front("==서울==은 ==한국==의 수도")).toBe("{{c1::서울}}은 {{c2::한국}}의 수도");
    expect(front("==日本==の首都は==東京==")).toBe("{{c1::日本}}の首都は{{c2::東京}}");
  });

  test("mixed, a highlight counts up from the highest hand-written number", () => {
    expect(front("==a== {{c1::b}} ==c== {{c4::d}}")).toBe(
      "{{c5::a}} {{c1::b}} {{c6::c}} {{c4::d}}",
    );
    expect(front("{{c1,7::a}} ==b==")).toBe("{{c1,7::a}} {{c8::b}}");
    expect(front("{{c1::a {{c2::b}} c}} ==d==")).toBe("{{c1::a {{c2::b}} c}} {{c3::d}}");
  });

  test("where the two overlap the hand-written one wins", () => {
    expect(front("==see {{c2::this}} here==")).toBe("see {{c2::this}} here");
    expect(front("{{c2::see ==this== here}}")).toBe("{{c2::see this here}}");
  });

  test("a highlight crosses lines and escapes HTML", () => {
    expect(front("==a < b\nnext== end")).toBe("{{c1::a &lt; b<br>next}} end");
  });

  test("a highlight that holds Anki's own markers is not cut short", () => {
    expect(front("==std::vec==")).toBe("{{c1::std:&#58;vec}}");
    expect(front("==f{g{x}}==")).toBe("{{c1::f{g{x&#125;&#125;}}");
  });

  test("a highlight in code stays code", () => {
    expect(front("==yes== `a ==no== b`\n```\n==no==\n```")).toBe(
      "{{c1::yes}} `a ==no== b`<pre><code>==no==</code></pre>",
    );
  });
});
