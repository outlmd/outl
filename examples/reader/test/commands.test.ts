import { describe, expect, test } from "bun:test";
import {
  MAX_TEXT,
  parseBlockId,
  parseLine,
  parseProgress,
  parseSlug,
  shouldWriteProgress,
} from "../src/args";
import {
  done,
  findHighlight,
  highlight,
  note,
  prefs,
  progress,
  queue,
  readLater,
  registerCommands,
  removeHighlight,
  setReading,
} from "../src/commands";
import { doneLine, logDone } from "../src/journal";
import { DEFAULT_PREFS } from "../src/prefs";
import { article, block, fakeCtx, page, propWrites } from "./fake-ctx";

const A = "on-reading-slowly-123456";
const hl = (id: string, at = "2", text = "> a passage") =>
  block(id, A, text, { at });

describe("validators", () => {
  test("parseSlug and parseBlockId accept tokens only", () => {
    expect(parseSlug("a-b")).toBe("a-b");
    for (const v of ["", 3, null, undefined, {}, "x".repeat(201)])
      expect(parseSlug(v)).toBeNull();
    expect(parseBlockId("01HZX")).toBe("01HZX");
    for (const v of ["", "a b", "a\nb", "x".repeat(65), 7, null])
      expect(parseBlockId(v)).toBeNull();
  });

  test("parseLine folds to one line and holds 1..2000 characters", () => {
    expect(parseLine("  one\ntwo\u0000three ")).toBe("one two three");
    expect(parseLine("x".repeat(MAX_TEXT))).toHaveLength(MAX_TEXT);
    expect(parseLine("x".repeat(MAX_TEXT + 1))).toBeNull();
    expect(parseLine("x".repeat(MAX_TEXT * 5))).toBeNull();
    for (const v of ["", " \n ", 4, null, undefined, ["a"]])
      expect(parseLine(v)).toBeNull();
  });

  test("parseProgress rounds and holds 0..100, refusing non numbers", () => {
    expect(parseProgress(41.6)).toBe(42);
    expect(parseProgress(250)).toBe(100);
    expect(parseProgress(-4)).toBe(0);
    for (const v of [
      "40",
      Number.NaN,
      Number.POSITIVE_INFINITY,
      null,
      undefined,
    ])
      expect(parseProgress(v)).toBeNull();
  });
});

describe("progress throttle", () => {
  test("written every ten points, at 100, or when final", () => {
    expect(shouldWriteProgress(0, 5, false)).toBe(false);
    expect(shouldWriteProgress(0, 10, false)).toBe(true);
    expect(shouldWriteProgress(40, 49, false)).toBe(false);
    expect(shouldWriteProgress(40, 50, false)).toBe(true);
    expect(shouldWriteProgress(50, 40, false)).toBe(true);
    expect(shouldWriteProgress(95, 100, false)).toBe(true);
    expect(shouldWriteProgress(40, 43, true)).toBe(true);
    expect(shouldWriteProgress(40, 40, true)).toBe(false);
    expect(shouldWriteProgress(100, 100, false)).toBe(false);
  });

  test("the handler applies it, and scrolling an unread article starts it", () => {
    const pages = [article(A, { progress: "40", reading: "reading" })];
    const small = fakeCtx({ pages });
    progress(small.ctx, { page: A, value: 44 });
    expect(small.writes).toEqual([]);

    const big = fakeCtx({ pages });
    progress(big.ctx, { page: A, value: 60 });
    expect(propWrites(big, A)).toEqual(["progress=60"]);

    const fresh = fakeCtx({ pages: [article(A)] });
    progress(fresh.ctx, { page: A, value: 12 });
    expect(propWrites(fresh, A)).toEqual(["progress=12", "reading=reading"]);

    const finalOne = fakeCtx({ pages });
    progress(finalOne.ctx, { page: A, value: 43, final: true });
    expect(propWrites(finalOne, A)).toEqual(["progress=43"]);
  });

  test("a bad value refuses and writes nothing", () => {
    const f = fakeCtx({ pages: [article(A)] });
    progress(f.ctx, { page: A, value: "70" });
    expect(f.writes).toEqual([]);
    expect(f.notes).toHaveLength(1);
  });
});

describe("refusals write nothing", () => {
  const pages = [article(A), page("notes", { type: "person" }), page("plain")];
  const bad: Array<[string, unknown]> = [
    [
      "a page that is not an article",
      { page: "notes", state: "done", value: 50, quote: "q", at: "1" },
    ],
    [
      "a page with no type",
      { page: "plain", state: "done", value: 50, quote: "q", at: "1" },
    ],
    [
      "a page that does not exist",
      { page: "ghost", state: "done", value: 50, quote: "q", at: "1" },
    ],
    ["no page", { state: "done", value: 50 }],
    ["a page that is not a string", { page: 7, state: "done" }],
    ["args that are not an object", "oops"],
    ["args that are an array", [A]],
  ];

  for (const [name, args] of bad) {
    test(name, () => {
      for (const run of [
        setReading,
        progress,
        done,
        highlight,
        note,
        removeHighlight,
      ]) {
        const f = fakeCtx({ pages });
        run(f.ctx, args as Record<string, unknown>);
        expect(f.writes).toEqual([]);
        expect(f.notes).toHaveLength(1);
      }
    });
  }

  test("a bad state, quote, position or block id", () => {
    const blocks = [hl("h1"), block("plain", A, "not a highlight")];
    const cases: Array<[typeof setReading, Record<string, unknown>]> = [
      [setReading, { page: A, state: "finished" }],
      [setReading, { page: A }],
      [highlight, { page: A, quote: "", at: "1" }],
      [highlight, { page: A, quote: "x".repeat(MAX_TEXT + 1), at: "1" }],
      [highlight, { page: A, quote: "ok", at: "5:9-3" }],
      [highlight, { page: A, quote: "ok", at: 5 }],
      [highlight, { page: A, quote: "ok" }],
      [note, { page: A, highlight: "h1", text: "" }],
      [note, { page: A, highlight: "plain", text: "fine" }],
      [note, { page: A, highlight: "ghost", text: "fine" }],
      [removeHighlight, { page: A, highlight: "plain" }],
      [removeHighlight, { page: A, highlight: 4 }],
    ];
    for (const [run, args] of cases) {
      const f = fakeCtx({ pages, blocks });
      run(f.ctx, args);
      expect(f.writes).toEqual([]);
      expect(f.notes).toHaveLength(1);
    }
  });

  test("a highlight that lives on another page is not this page's", () => {
    const other = article("other-111111");
    const f = fakeCtx({
      pages: [article(A), other],
      blocks: [block("h9", "other-111111", "> x", { at: "1" })],
    });
    removeHighlight(f.ctx, { page: A, highlight: "h9" });
    note(f.ctx, { page: A, highlight: "h9", text: "hello" });
    expect(f.writes).toEqual([]);
    expect(findHighlight(f.ctx, A, "h9")).toBeNull();
  });

  test("highlight, note and remove from the palette only explain", () => {
    for (const run of [highlight, note, removeHighlight]) {
      const f = fakeCtx({ pages: [article(A, { reading: "reading" })] });
      run(f.ctx, undefined);
      expect(f.writes).toEqual([]);
      expect(f.notes).toHaveLength(1);
    }
  });
});

describe("set-reading, progress and done from the palette", () => {
  test("act on the only reading article", () => {
    const f = fakeCtx({
      pages: [article(A, { reading: "reading" }), article("other-1")],
    });
    done(f.ctx, undefined);
    expect(propWrites(f, A)).toEqual(["reading=done"]);
  });

  test("notify when there is none, or more than one", () => {
    const none = fakeCtx({ pages: [article(A)] });
    done(none.ctx, undefined);
    expect(none.writes).toEqual([]);
    expect(none.notes).toHaveLength(1);

    const two = fakeCtx({
      pages: [
        article(A, { reading: "reading" }),
        article("b-2", { reading: "reading" }),
      ],
    });
    for (const run of [setReading, progress, done]) run(two.ctx, undefined);
    expect(two.writes).toEqual([]);
    expect(two.notes).toHaveLength(3);
  });

  test("set-reading and progress need a state or a value to act on", () => {
    const f = fakeCtx({ pages: [article(A, { reading: "reading" })] });
    setReading(f.ctx, undefined);
    progress(f.ctx, undefined);
    expect(f.writes).toEqual([]);
    expect(f.notes).toHaveLength(2);
  });
});

describe("set-reading", () => {
  test("writes the state, and nothing when it already holds", () => {
    const f = fakeCtx({ pages: [article(A)] });
    setReading(f.ctx, { page: A, state: "reading" });
    expect(propWrites(f, A)).toEqual(["reading=reading"]);

    const same = fakeCtx({ pages: [article(A, { reading: "reading" })] });
    setReading(same.ctx, { page: A, state: "reading" });
    expect(same.writes).toEqual([]);
  });

  test("the queue's tab is remembered on the device, not in the page", () => {
    const f = fakeCtx({ pages: [article(A)] });
    setReading(f.ctx, { page: A, state: "reading", tab: "unread" });
    expect(f.store.get("queue-tab")).toBe("unread");
    setReading(f.ctx, { page: A, state: "reading", tab: "nonsense" });
    expect(f.store.get("queue-tab")).toBe("unread");
  });
});

describe("done and the journal", () => {
  test("marking done writes the state and exactly one journal block linking the page by slug", () => {
    const f = fakeCtx({
      pages: [article(A, { reading: "reading" }, "On Reading Slowly")],
      blocks: [
        hl("h1"),
        hl("h2", "3:1-9"),
        block("n1", A, "a note", undefined, "h1"),
      ],
      today: "2026-06-05",
    });
    done(f.ctx, { page: A });
    expect(propWrites(f, A)).toEqual(["reading=done"]);
    const journal = f.writes.filter((w) => w.op === "appendTree");
    expect(journal).toEqual([
      {
        op: "appendTree",
        slug: "2026-06-05",
        tree: [{ text: `Finished reading [[${A}]] (2 highlights)` }],
      },
    ]);
  });

  test("done through set-reading takes the same road", () => {
    const f = fakeCtx({ pages: [article(A, { reading: "reading" })] });
    setReading(f.ctx, { page: A, state: "done" });
    expect(f.writes.filter((w) => w.op === "appendTree")).toHaveLength(1);
  });

  test("marking done twice writes nothing the second time", () => {
    const f = fakeCtx({ pages: [article(A, { reading: "done" })] });
    done(f.ctx, { page: A });
    setReading(f.ctx, { page: A, state: "done" });
    expect(f.writes).toEqual([]);
  });

  test("a day that already has the line is not written again", () => {
    const f = fakeCtx({
      pages: [article(A, { reading: "reading" })],
      blocks: [block("j1", "2026-06-01", doneLine(A, 0))],
    });
    done(f.ctx, { page: A });
    expect(propWrites(f, A)).toEqual(["reading=done"]);
    expect(f.writes.some((w) => w.op === "appendTree")).toBe(false);
    expect(logDone(f.ctx, A)).toBe(false);
  });

  test("progress, capture and other states never touch the journal", () => {
    const f = fakeCtx({ pages: [article(A)] });
    progress(f.ctx, { page: A, value: 100 });
    setReading(f.ctx, { page: A, state: "reading" });
    setReading(f.ctx, { page: A, state: "unread" });
    expect(f.writes.some((w) => w.op === "appendTree")).toBe(false);
  });

  test("the line counts highlights in words", () => {
    expect(doneLine("s", 0)).toBe("Finished reading [[s]] (no highlights)");
    expect(doneLine("s", 1)).toBe("Finished reading [[s]] (1 highlight)");
    expect(doneLine("s", 7)).toBe("Finished reading [[s]] (7 highlights)");
  });
});

describe("highlights", () => {
  const pages = [article(A, { reading: "reading" })];

  test("a highlight is a quote block with at::", () => {
    const f = fakeCtx({ pages });
    highlight(f.ctx, {
      page: A,
      quote: "  a  passage\nthat wraps ",
      at: "12:40-118",
    });
    expect(f.writes).toEqual([
      {
        op: "appendTree",
        slug: A,
        tree: [{ text: "> a passage that wraps", props: { at: "12:40-118" } }],
      },
    ]);
  });

  test("the same highlight sent twice is written once", () => {
    const f = fakeCtx({
      pages,
      blocks: [hl("h1", "12:40-118", "> a passage")],
    });
    highlight(f.ctx, { page: A, quote: "a passage", at: "12:40-118" });
    expect(f.writes).toEqual([]);
  });

  test("article markup in a quote is written as code spans, at:: untouched", () => {
    const f = fakeCtx({ pages });
    highlight(f.ctx, {
      page: A,
      quote: "see [[x]] and #tag, ![[page]] ((blk-abc123))",
      at: "3:4-60",
    });
    expect(f.writes).toEqual([
      {
        op: "appendTree",
        slug: A,
        tree: [
          {
            text: "> see `[[x]]` and `#tag`, `![[page]]` `((blk-abc123))`",
            props: { at: "3:4-60" },
          },
        ],
      },
    ]);
  });

  test("a neutralized quote sent twice is written once", () => {
    const f = fakeCtx({
      pages,
      blocks: [hl("h1", "3:4-60", "> see `[[x]]`")],
    });
    highlight(f.ctx, { page: A, quote: "see [[x]]", at: "3:4-60" });
    expect(f.writes).toEqual([]);
  });

  test("a typed note keeps its markup", () => {
    const f = fakeCtx({
      pages,
      blocks: [hl("h1", "1", "> a passage")],
    });
    note(f.ctx, { page: A, highlight: "h1", text: "see [[x]] #later" });
    expect(f.writes).toEqual([
      { op: "blockAppendTree", parent: "h1", tree: [{ text: "see [[x]] #later" }] },
    ]);
  });

  test("an article stops taking highlights at the cap", () => {
    const blocks = Array.from({ length: 500 }, (_, i) =>
      hl(`h${i}`, String(i)),
    );
    const f = fakeCtx({ pages, blocks });
    highlight(f.ctx, { page: A, quote: "one more", at: "999" });
    expect(f.writes).toEqual([]);
    expect(f.notes).toHaveLength(1);
  });

  test("a note is a child of its highlight, once", () => {
    const f = fakeCtx({ pages, blocks: [hl("h1")] });
    note(f.ctx, { page: A, highlight: "h1", text: "  worth\nrereading " });
    expect(f.writes).toEqual([
      {
        op: "blockAppendTree",
        parent: "h1",
        tree: [{ text: "worth rereading" }],
      },
    ]);

    const again = fakeCtx({
      pages,
      blocks: [hl("h1"), block("n", A, "worth rereading", undefined, "h1")],
    });
    note(again.ctx, { page: A, highlight: "h1", text: "worth rereading" });
    expect(again.writes).toEqual([]);
  });

  test("remove deletes the highlight block", () => {
    const f = fakeCtx({ pages, blocks: [hl("h1")] });
    removeHighlight(f.ctx, { page: A, highlight: "h1" });
    expect(f.writes).toEqual([{ op: "delete", id: "h1" }]);
  });
});

describe("prefs", () => {
  test("validates, merges with what is stored and writes only a change", () => {
    const f = fakeCtx();
    prefs(f.ctx, { theme: "sepia", size: 22, width: 9999, extra: "dropped" });
    expect(f.store.get("prefs")).toEqual({
      theme: "sepia",
      size: 22,
      width: 90,
    });

    const same = fakeCtx();
    prefs(same.ctx, { theme: DEFAULT_PREFS.theme });
    expect(same.writes).toEqual([]);

    const junk = fakeCtx();
    prefs(junk.ctx, { theme: "neon", size: "big" });
    expect(junk.writes).toEqual([]);
  });

  test("from the palette it says what is set", () => {
    const f = fakeCtx();
    prefs(f.ctx, undefined);
    expect(f.writes).toEqual([]);
    expect(f.notes[0]).toContain("auto theme");
  });
});

describe("queue and read-later", () => {
  test("queue creates the page once and is idempotent", () => {
    const f = fakeCtx();
    queue(f.ctx);
    expect(f.writes).toEqual([
      { op: "create", slug: "reading-queue" },
      {
        op: "setProp",
        slug: "reading-queue",
        key: "type",
        value: "reading-queue",
      },
    ]);
    expect(f.notes).toHaveLength(1);

    const again = fakeCtx({
      pages: [page("reading-queue", { type: "reading-queue" })],
    });
    queue(again.ctx);
    expect(again.writes).toEqual([]);
    expect(again.notes).toHaveLength(1);
  });

  test("queue adopts an untyped page of that name but never one that is something else", () => {
    const empty = fakeCtx({ pages: [page("reading-queue")] });
    queue(empty.ctx);
    expect(propWrites(empty, "reading-queue")).toEqual(["type=reading-queue"]);

    const other = fakeCtx({
      pages: [page("reading-queue", { type: "project" })],
    });
    queue(other.ctx);
    expect(other.writes).toEqual([]);
    expect(other.notes).toHaveLength(1);
  });

  test("read-later only explains and never writes", () => {
    const f = fakeCtx();
    readLater(f.ctx);
    expect(f.writes).toEqual([]);
    expect(f.notes[0]).toContain("outl capture --read");
  });
});

describe("registration", () => {
  test("every command the manifest declares has a handler", () => {
    const f = fakeCtx();
    registerCommands(f.ctx);
    expect([...f.handlers.keys()].sort()).toEqual(
      [
        "done",
        "highlight",
        "note",
        "prefs",
        "progress",
        "queue",
        "read-later",
        "remove-highlight",
        "set-reading",
      ].sort(),
    );
  });

  test("a registered handler passes the palette's undefined through", () => {
    const f = fakeCtx({ pages: [article(A, { reading: "reading" })] });
    registerCommands(f.ctx);
    f.handlers.get("done")!(undefined);
    expect(propWrites(f, A)).toEqual(["reading=done"]);
  });
});
