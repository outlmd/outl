import { describe, expect, test } from "bun:test";
import { literal, readable } from "../src/literal";

describe("literal", () => {
  test("each outl token is written as a code span", () => {
    expect(literal("see [[x]] now")).toBe("see `[[x]]` now");
    expect(literal("a #tag b")).toBe("a `#tag` b");
    expect(literal("![[page]]")).toBe("`![[page]]`");
    expect(literal("((blk-abc123))")).toBe("`((blk-abc123))`");
    expect(literal("!((blk-abc123))")).toBe("`!((blk-abc123))`");
    expect(literal("ask [[@person]]")).toBe("ask `[[@person]]`");
  });

  test("a tag counts even inside a word", () => {
    expect(literal("foo#bar")).toBe("foo`#bar`");
    expect(literal("#a/b-c_d.")).toBe("`#a/b-c_d`.");
  });

  test("a normal sentence is unchanged", () => {
    for (const s of [
      "C# costs $5 (approx), see https://x.com/#a.",
      "Just words, (parentheses), and [brackets].",
      "Wow! ((really)) not a ref, and # alone.",
      "a `code #span [[x]]` stays",
    ]) {
      expect(literal(s)).toBe(s);
    }
  });

  test("a URL fragment is not a tag", () => {
    expect(literal("see (https://x.com/a#frag) and <https://y.com/#z>")).toBe(
      "see (https://x.com/a#frag) and <https://y.com/#z>",
    );
  });

  test("an unpaired backtick before a token cannot pair with the span we open", () => {
    expect(literal("it`s [[x]]")).toBe("it's `[[x]]`");
    expect(literal("[[x]] it`s")).toBe("`[[x]]` it`s");
  });

  test("a backtick inside a name is replaced", () => {
    expect(literal("[[a`b]]")).toBe("`[[a'b]]`");
  });

  test("nothing is left for the tokenizer: every token sits in a span", () => {
    const out = literal("[[a]] ((blk-abc123)) #t !((blk-abc123)) ![[p]] #u");
    expect(out.replace(/`[^`]*`/g, "")).toBe("     ");
    expect(out).toBe(
      "`[[a]]` `((blk-abc123))` `#t` `!((blk-abc123))` `![[p]]` `#u`",
    );
  });

  test("readable undoes it for display", () => {
    for (const s of [
      "see [[x]] now",
      "a #tag b",
      "![[page]]",
      "((blk-abc123))",
      "!((blk-abc123))",
      "ask [[@person]]",
      "a normal sentence.",
    ]) {
      expect(readable(literal(s))).toBe(s);
    }
  });
});
