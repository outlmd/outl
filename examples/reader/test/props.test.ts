import { describe, expect, test } from "bun:test";
import {
  escapeHtml,
  hostOf,
  isArticle,
  isHighlight,
  isQueue,
  isReadingState,
  minutesFor,
  oneLine,
  progressOf,
  prop,
  quoteOf,
  slugify,
  stateOf,
  titleOf,
  typeOf,
} from "../src/props";

describe("property reads", () => {
  test("prop matches the key without regard to case", () => {
    expect(prop({ Reading: "done" }, "reading")).toBe("done");
    expect(prop(undefined, "reading")).toBeUndefined();
    expect(prop({}, "reading")).toBeUndefined();
  });

  test("typeOf and isArticle ignore case and padding", () => {
    expect(typeOf({ type: " Article " })).toBe("article");
    expect(isArticle({ props: { type: "ARTICLE" } })).toBe(true);
    expect(isArticle({ props: { type: "person" } })).toBe(false);
    expect(isArticle({})).toBe(false);
    expect(isQueue({ props: { type: "reading-queue" } })).toBe(true);
  });

  test("stateOf falls back to unread for anything that is not a state", () => {
    expect(stateOf({ reading: "Reading" })).toBe("reading");
    expect(stateOf({ reading: "done" })).toBe("done");
    expect(stateOf({ reading: "started" })).toBe("unread");
    expect(stateOf({ status: "done" })).toBe("unread");
    expect(stateOf(undefined)).toBe("unread");
    expect(isReadingState("done")).toBe(true);
    expect(isReadingState("Done")).toBe(false);
    expect(isReadingState(3)).toBe(false);
  });

  test("progressOf is an integer held to 0..100", () => {
    expect(progressOf({ progress: "40" })).toBe(40);
    expect(progressOf({ progress: "140" })).toBe(100);
    expect(progressOf({ progress: "-5" })).toBe(0);
    expect(progressOf({ progress: "abc" })).toBe(0);
    expect(progressOf(undefined)).toBe(0);
  });

  test("titleOf prefers title:: over the page title", () => {
    expect(
      titleOf({ title: "slug-x", props: { title: "  A  real\ntitle " } }),
    ).toBe("A real title");
    expect(titleOf({ title: "slug-x" })).toBe("slug-x");
    expect(titleOf({ title: "slug-x", props: { title: "  " } })).toBe("slug-x");
  });
});

describe("text helpers", () => {
  test("oneLine folds every run of whitespace", () => {
    expect(oneLine("  a\n\n b\t c  ")).toBe("a b c");
  });

  test("slugify is lowercase kebab-case, at most 40 characters, never ending in a dash", () => {
    expect(slugify("Hello, World!")).toBe("hello-world");
    expect(slugify("日本語")).toBe("");
    const long = slugify("a".repeat(39) + " bbbb");
    expect(long.length).toBeLessThanOrEqual(40);
    expect(long.endsWith("-")).toBe(false);
  });

  test("hostOf reads the host of an http(s) URL", () => {
    expect(hostOf("https://example.com/a?b=1")).toBe("example.com");
    expect(hostOf("http://example.com:8080/")).toBe("example.com");
    expect(hostOf("ftp://example.com")).toBe("");
    expect(hostOf("nonsense")).toBe("");
  });

  test("escapeHtml escapes the five characters that break out of text and attributes", () => {
    expect(escapeHtml(`<a href="x" onclick='y'>&`)).toBe(
      "&lt;a href=&quot;x&quot; onclick=&#39;y&#39;&gt;&amp;",
    );
  });

  test("minutesFor is at least one minute", () => {
    expect(minutesFor(0)).toBe(1);
    expect(minutesFor(230)).toBe(1);
    expect(minutesFor(2300)).toBe(10);
  });
});

describe("highlights", () => {
  test("a highlight is a quote block with a readable at::", () => {
    expect(isHighlight({ text: "> a quote", props: { at: "3" } })).toBe(true);
    expect(isHighlight({ text: "> a quote", props: { at: "3:1-9" } })).toBe(
      true,
    );
    expect(isHighlight({ text: "> a quote" })).toBe(false);
    expect(isHighlight({ text: "> a quote", props: { at: "junk" } })).toBe(
      false,
    );
    expect(isHighlight({ text: "a quote", props: { at: "3" } })).toBe(false);
  });

  test("quoteOf drops the marker", () => {
    expect(quoteOf({ text: "> hello there" })).toBe("hello there");
    expect(quoteOf({ text: ">   spaced " })).toBe("spaced");
  });
});
