import { describe, expect, test } from "bun:test";
import type { ReadLaterEvent } from "@outl/plugin-sdk";
import {
  articleProps,
  articleSlug,
  bodyLink,
  onReadLater,
} from "../src/capture";
import { listPages } from "../src/journal";
import { article, fakeCtx, propWrites } from "./fake-ctx";

const ev = (over: Partial<ReadLaterEvent> = {}): ReadLaterEvent => ({
  captureId: "01HZXABCDEF123456",
  url: "https://example.com/post?id=1",
  title: "On Reading Slowly",
  byline: "Ada Lovelace",
  siteName: "Example",
  wordCount: 2300,
  assetPath: `assets/${"a".repeat(64)}.md`,
  capturedAtMs: 0,
  journal: "2026-06-01",
  ...over,
});

describe("slug", () => {
  test("title, then host, then article, always with the id tail", () => {
    expect(articleSlug(ev())).toBe("on-reading-slowly-123456");
    expect(articleSlug(ev({ title: undefined }))).toBe("example-com-123456");
    expect(articleSlug(ev({ title: "日本語", url: "nonsense" }))).toBe(
      "article-123456",
    );
  });

  test("two captures of one title stay on two pages", () => {
    expect(articleSlug(ev({ captureId: "AAAAAAAAAAAAAA111111" }))).not.toBe(
      articleSlug(ev({ captureId: "AAAAAAAAAAAAAA222222" })),
    );
  });
});

describe("page properties", () => {
  test("the data model of a capture", () => {
    const f = fakeCtx({ today: "2026-06-02" });
    onReadLater(f.ctx, ev());
    const slug = "on-reading-slowly-123456";
    expect(f.writes[0]).toEqual({ op: "create", slug });
    expect(propWrites(f, slug)).toEqual([
      "type=article",
      "reading=unread",
      "title=On Reading Slowly",
      "url=https://example.com/post?id=1",
      "author=Ada Lovelace",
      "site=Example",
      "saved=2026-06-02",
      `asset=assets/${"a".repeat(64)}.md`,
      "capture-id=01HZXABCDEF123456",
      "progress=0",
      "words=2300",
    ]);
    expect(f.writes.at(-1)).toEqual({
      op: "appendTree",
      slug,
      tree: [{ text: "[On Reading Slowly](https://example.com/post?id=1)" }],
    });
  });

  test("the article text never becomes blocks", () => {
    const f = fakeCtx();
    onReadLater(
      f.ctx,
      ev({ excerpt: "A long excerpt that must stay out of the page." }),
    );
    const trees = f.writes.filter((w) => w.op === "appendTree");
    expect(trees).toHaveLength(1);
    expect(JSON.stringify(trees)).not.toContain("excerpt");
    expect(JSON.stringify(trees)).not.toContain("A long excerpt");
  });

  test("a failed capture is still filed, with the error and no article fields", () => {
    const f = fakeCtx();
    onReadLater(f.ctx, {
      captureId: "01HZXZZZZZ000001",
      url: "https://down.example.org/x",
      capturedAtMs: 0,
      journal: "2026-06-01",
      error: "timed out\nafter 10s",
    });
    const props = propWrites(f, "down-example-org-000001");
    expect(props).toContain("title=down.example.org");
    expect(props).toContain("error=timed out after 10s");
    expect(props).toContain("reading=unread");
    expect(
      props.some(
        (p) =>
          p.startsWith("asset=") ||
          p.startsWith("words=") ||
          p.startsWith("author="),
      ),
    ).toBe(false);
  });

  test("values are one line and bounded", () => {
    const props = articleProps(
      ev({ title: `Two\nlines ${"x".repeat(500)}`, byline: "a\n\nb" }),
      "2026-06-01",
    );
    const title = props.find(([k]) => k === "title")![1];
    expect(title.includes("\n")).toBe(false);
    expect(title.length).toBeLessThanOrEqual(300);
    expect(props.find(([k]) => k === "author")![1]).toBe("a b");
  });

  test("an unusable word count is left out", () => {
    for (const wordCount of [undefined, 0, -3, Number.NaN]) {
      expect(
        articleProps(ev({ wordCount }), "d").some(([k]) => k === "words"),
      ).toBe(false);
    }
  });

  test("the body link survives awkward titles and URLs", () => {
    expect(bodyLink("A [b] c", "https://x.test/a (b)")).toBe(
      "[A b c](https://x.test/a%20%28b%29)",
    );
  });

  test("only http and https URLs become a link; any other scheme writes the label", () => {
    expect(bodyLink("t", "https://e.x/a")).toBe("[t](https://e.x/a)");
    expect(bodyLink("t", "http://e.x/a")).toBe("[t](http://e.x/a)");
    for (const url of ["javascript:alert(1)", "ftp://h/x", "mailto:a@b", "file:///etc/passwd", "nonsense"]) {
      expect(bodyLink("t", url)).toBe("t");
    }
  });

  test("a label that would read as markup stays text", () => {
    expect(bodyLink("#news today", "ftp://h/x")).toBe("`#news` today");
    expect(bodyLink("see ((blk-abc123))", "mailto:a@b")).toBe("see `((blk-abc123))`");
  });
});

describe("replays", () => {
  test("the same capture id writes nothing the second time", () => {
    const f = fakeCtx({
      pages: [
        article("on-reading-slowly-123456", {
          "capture-id": "01HZXABCDEF123456",
        }),
      ],
    });
    onReadLater(f.ctx, ev());
    expect(f.writes).toEqual([]);
  });

  test("another capture id is filed", () => {
    const f = fakeCtx({
      pages: [article("other", { "capture-id": "something-else" })],
    });
    onReadLater(f.ctx, ev());
    expect(f.writes.length).toBeGreaterThan(0);
  });

  test("an event without an id or a URL writes nothing, so the host falls back", () => {
    const f = fakeCtx();
    onReadLater(f.ctx, ev({ captureId: "" }));
    onReadLater(f.ctx, ev({ url: "  " }));
    expect(f.writes).toEqual([]);
  });
});

describe("reads", () => {
  test("a thenable answer is read as empty instead of iterated", () => {
    const f = fakeCtx({ pages: [article("a")], asyncReads: true });
    expect(listPages(f.ctx)).toEqual([]);
    expect(listPages(fakeCtx({ pages: [article("a")] }).ctx)).toHaveLength(1);
  });
});
