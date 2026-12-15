/**
 * The article frame script, executed for real in happy-dom (see `dom.ts`).
 *
 * The document is `articleView` over a real article from the demo workspace,
 * or over a small Markdown of our own where offsets need markup in the way.
 * Everything the script posts goes through `wellFormed` (type, a command the
 * manifest declares, args far below the bridge limit) and, in the contract
 * block, through the real command handlers.
 */

import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import type { PageViewResult, PluginContext } from "@outl/plugin-sdk";
import { parseAt } from "../src/at";
import { articleView } from "../src/article-view";
import { registerCommands } from "../src/commands";
import {
  ARTICLE,
  Frame,
  declaredCommands,
  demoCtx,
  demoPage,
  type FrameOptions,
  type HighlightSeed,
  type Posted,
} from "./dom";
import { fakeCtx } from "./fake-ctx";

const DECLARED = declaredCommands();

function richHtml(
  over: Record<string, string>,
  hl: HighlightSeed[],
  md?: string,
  store: Record<string, unknown> = {},
): string {
  // The page title differs from the article's own heading on purpose: these
  // tests count paragraphs from data-i 0, and a repeated title would be dropped.
  const r: PageViewResult = articleView(
    demoPage({ title: "Frame fixture", ...over }, hl),
    demoCtx(store, md),
  );
  if (r === null || r.kind !== "rich") throw new Error("expected a rich view");
  return r.html;
}

function load(
  over: Record<string, string> = {},
  hl: HighlightSeed[] = [],
  opts: FrameOptions = {},
  md?: string,
): Frame {
  return new Frame(richHtml(over, hl, md), opts);
}

/** Every post is a command the manifest declares, about this page, and small. */
function wellFormed(posts: readonly Posted[]): void {
  for (const p of posts) {
    expect(p.type).toBe("outl:command");
    expect(DECLARED).toContain(p.command);
    if (p.command !== "prefs") expect(p.args.page).toBe(ARTICLE);
    expect(Buffer.byteLength(JSON.stringify(p.args))).toBeLessThan(16 * 1024);
  }
}

const READING = { reading: "reading", progress: "0" };
const MD = [
  "First paragraph with *emphasis* and a [link](http://x.y) and **bold** words.",
  "Second paragraph, plain.",
  "😀 smile then text after the emoji.",
  "Fourth paragraph closes the document.",
].join("\n\n");

let f: Frame;
// A script that throws is a failed test even when the assertions after it hold.
afterEach(() => expect(f.errors).toEqual([]));

describe("boot", () => {
  test("the script runs: prefs applied, progress painted, nothing posted, nothing pending", () => {
    f = load({ reading: "reading", progress: "40" }, [], {
      scrollHeight: 2600,
    });
    expect(f.doc.documentElement.className).toBe("theme-auto");
    expect(f.doc.documentElement.getAttribute("data-theme")).toBe("auto");
    expect(f.doc.documentElement.style.getPropertyValue("--size")).toBe("19px");
    expect(f.doc.documentElement.style.getPropertyValue("--width")).toBe(
      "66ch",
    );
    expect(f.$("#fill").style.width).toBe("40%");
    expect(f.$("#bar").getAttribute("aria-valuenow")).toBe("40");
    expect(f.$("#left").textContent).toMatch(/min left$/);
    f.advance(10_000);
    expect(f.posts).toEqual([]);
    expect(f.pending).toBe(0);
  });

  test("a stored preference is what the script starts from", () => {
    f = new Frame(
      richHtml(READING, [], undefined, {
        prefs: { theme: "sepia", size: 24, width: 50 },
      }),
    );
    expect(f.doc.documentElement.className).toBe("theme-sepia");
    expect(f.doc.documentElement.style.getPropertyValue("--size")).toBe("24px");
    expect(
      f
        .all("[data-pref^='theme:']")
        .filter((b) => b.getAttribute("aria-pressed") === "true")
        .map((b) => b.getAttribute("data-pref")),
    ).toEqual(["theme:sepia"]);
  });
});

describe("keyboard: moving", () => {
  beforeEach(() => {
    f = load(READING);
  });

  test("j picks the first visible paragraph, then moves; k moves back; both clamp", () => {
    const n = f.all("#art [data-i]").length;
    const cur = () => f.all("#art .cur").map((e) => e.getAttribute("data-i"));
    expect(cur()).toEqual([]);
    f.key("j");
    expect(cur()).toEqual(["0"]);
    f.key("j");
    f.key("ArrowDown");
    expect(cur()).toEqual(["2"]);
    f.key("k");
    f.key("ArrowUp");
    expect(cur()).toEqual(["0"]);
    f.key("k");
    expect(cur()).toEqual(["0"]);
    for (let i = 0; i < n + 3; i++) f.key("j");
    expect(cur()).toEqual([String(n - 1)]);
    expect(f.posts).toEqual([]);
  });

  test("moving past the viewport scrolls the paragraph into view", () => {
    f.key("j");
    expect(f.scrolledTo).toEqual([]);
    for (let i = 0; i < 6; i++) f.key("j");
    expect(f.scrolledTo.length).toBeGreaterThan(0);
    expect(f.scrolledTo.at(-1)).toBe(6);
    expect(f.win.scrollY).toBeGreaterThan(0);
  });

  test("handled keys are prevented, unknown keys and modified keys are left alone", () => {
    expect(f.key("j").defaultPrevented).toBe(true);
    expect(f.key("x").defaultPrevented).toBe(false);
    expect(f.key("j", f.doc, { ctrlKey: true }).defaultPrevented).toBe(false);
    expect(f.key("j", f.doc, { metaKey: true }).defaultPrevented).toBe(false);
    expect(f.all("#art .cur").length).toBe(1);
  });

  test("a key typed into the note field is text, not a shortcut", () => {
    f.key("j");
    f.key("n");
    const input = f.$<HTMLInputElement>("#ni");
    input.value = "d";
    expect(f.key("d", input).defaultPrevented).toBe(false);
    expect(f.key("j", input).defaultPrevented).toBe(false);
    expect(f.posts).toEqual([]);
    expect(f.all("#art .cur")[0]?.getAttribute("data-i")).toBe("0");
  });
});

describe("keyboard: highlight and note", () => {
  beforeEach(() => {
    f = load(READING);
  });

  test("h posts a highlight of the focused paragraph: {page, quote, at}", () => {
    f.key("j");
    f.key("j");
    f.key("j");
    f.key("h");
    expect(f.posts).toHaveLength(1);
    const [p] = f.posts as [Posted];
    wellFormed(f.posts);
    expect(p.command).toBe("highlight");
    expect(Object.keys(p.args).sort()).toEqual(["at", "page", "quote"]);
    expect(p.args.at).toBe("2");
    expect(p.args.quote).toBe(f.text(2).replace(/\s+/g, " ").trim());
    expect(parseAt(p.args.at as string)).toEqual({ para: 2 });
    expect(f.hidden("tools")).toBe(true);
  });

  test("h with nothing picked says so and posts nothing", () => {
    f.key("h");
    expect(f.posts).toEqual([]);
    expect(f.hidden("msg")).toBe(false);
    expect(f.$("#msg").textContent).toContain("press j");
    f.advance(3000);
    expect(f.hidden("msg")).toBe(true);
  });

  test("h on a paragraph that is already highlighted does not post it twice", () => {
    f = load(READING, [{ id: "h1", at: "0" }]);
    f.key("j");
    f.key("h");
    expect(f.posts).toEqual([]);
    expect(f.$("#msg").textContent).toBe("Already highlighted.");
  });

  test("n opens the note field, Enter on a highlighted paragraph posts the note", () => {
    f = load(READING, [{ id: "h1", at: "0" }]);
    f.key("j");
    f.key("n");
    expect(f.hidden("nf")).toBe(false);
    expect(f.doc.activeElement).toBe(f.$("#ni"));
    const input = f.$<HTMLInputElement>("#ni");
    input.value = "  worth   a re-read \n ";
    expect(f.key("Enter", input).defaultPrevented).toBe(true);
    expect(f.posts).toEqual([
      {
        type: "outl:command",
        command: "note",
        args: { page: ARTICLE, highlight: "h1", text: "worth a re-read" },
      },
    ]);
    expect(f.hidden("tools")).toBe(true);
  });

  test("an empty note posts nothing and keeps the field open", () => {
    f.key("j");
    f.key("n");
    f.key("Enter", f.$("#ni"));
    expect(f.posts).toEqual([]);
    expect(f.hidden("nf")).toBe(false);
  });

  test("Escape closes the toolbar without posting", () => {
    f.key("j");
    f.key("n");
    f.key("Escape");
    expect(f.hidden("tools")).toBe(true);
    expect(f.posts).toEqual([]);
  });

  test("a note on a new passage posts the highlight first, and the reloaded frame posts the note", () => {
    f.key("j");
    f.key("j");
    f.key("n");
    const input = f.$<HTMLInputElement>("#ni");
    input.value = "remember this";
    f.key("Enter", input);
    expect(f.take()).toEqual([
      {
        type: "outl:command",
        command: "highlight",
        args: { page: ARTICLE, quote: f.text(1).trim(), at: "1" },
      },
    ]);
    expect(JSON.parse(f.win.name).pn).toMatchObject({
      at: "1",
      text: "remember this",
    });

    // The host applied the highlight and re-rendered: a new frame, same window.name.
    const g = new Frame(richHtml(READING, [{ id: "new-1", at: "1" }]), {
      name: f.win.name,
      now: f.now + 800,
    });
    expect(g.posts).toEqual([
      {
        type: "outl:command",
        command: "note",
        args: { page: ARTICLE, highlight: "new-1", text: "remember this" },
      },
    ]);
    // ...and the note is not posted again by the frame after that.
    const h = new Frame(richHtml(READING, [{ id: "new-1", at: "1" }]), {
      name: g.win.name,
      now: g.now + 800,
    });
    h.advance(10_000);
    expect(h.posts).toEqual([]);
  });

  test("a pending note whose highlight never shows up is dropped, not posted later", () => {
    f.key("j");
    f.key("n");
    f.$<HTMLInputElement>("#ni").value = "x";
    f.key("Enter", f.$("#ni"));
    const g = new Frame(richHtml(READING, []), {
      name: f.win.name,
      now: f.now + 800,
    });
    g.advance(60_000);
    expect(g.posts).toEqual([]);
  });
});

describe("keyboard: reading state and preferences", () => {
  beforeEach(() => {
    f = load(READING);
  });

  test("d posts done, u posts set-reading unread", () => {
    f.key("d");
    expect(f.take()).toEqual([
      { type: "outl:command", command: "done", args: { page: ARTICLE } },
    ]);
    f.advance(100);
    f.key("u");
    expect(f.take()).toEqual([
      {
        type: "outl:command",
        command: "set-reading",
        args: { page: ARTICLE, state: "unread" },
      },
    ]);
  });

  test("d on a done article and u on an unread one only say so", () => {
    f = load({ reading: "done", progress: "100" });
    f.key("d");
    expect(f.posts).toEqual([]);
    expect(f.$("#msg").textContent).toBe("Already marked done.");
    f.key("u");
    expect(f.posts).toHaveLength(1);
    f = load({ reading: "unread" });
    f.key("u");
    expect(f.posts).toEqual([]);
    expect(f.$("#msg").textContent).toBe("Already unread.");
  });

  test("the Mark done buttons post done", () => {
    for (const b of f.all("button[data-act=done]")) {
      f.click(b);
      f.advance(120);
    }
    expect(f.posts.map((p) => p.command)).toEqual(["done", "done"]);
    wellFormed(f.posts);
  });

  test("+ and - change the size and post it once, after the pause", () => {
    f.key("+");
    f.key("+");
    f.key("=");
    expect(f.doc.documentElement.style.getPropertyValue("--size")).toBe("22px");
    expect(f.posts).toEqual([]);
    f.advance(399);
    expect(f.posts).toEqual([]);
    f.advance(1);
    expect(f.posts).toEqual([
      {
        type: "outl:command",
        command: "prefs",
        args: { theme: "auto", size: 22, width: 66 },
      },
    ]);
    f.advance(100);
    f.key("-");
    f.advance(400);
    expect(f.posts.at(-1)?.args).toEqual({
      theme: "auto",
      size: 21,
      width: 66,
    });
    wellFormed(f.posts);
  });

  test("the size stops at the limits", () => {
    for (let i = 0; i < 30; i++) f.key("+");
    expect(f.doc.documentElement.style.getPropertyValue("--size")).toBe("30px");
    for (let i = 0; i < 30; i++) f.key("-");
    expect(f.doc.documentElement.style.getPropertyValue("--size")).toBe("14px");
  });

  test("the Aa sheet: theme and width buttons", () => {
    f.click(f.$("[data-act=aa]"));
    expect(f.hidden("sheet")).toBe(false);
    f.click(f.$("[data-pref='theme:dark']"));
    f.click(f.$("[data-pref='width:4']"));
    f.click(f.$("[data-pref='size:-1']"));
    expect(f.doc.documentElement.className).toBe("theme-dark");
    expect(f.$("[data-pref='theme:dark']").getAttribute("aria-pressed")).toBe(
      "true",
    );
    expect(f.$("[data-pref='theme:auto']").getAttribute("aria-pressed")).toBe(
      "false",
    );
    f.advance(400);
    expect(f.posts).toEqual([
      {
        type: "outl:command",
        command: "prefs",
        args: { theme: "dark", size: 18, width: 70 },
      },
    ]);
  });

  test("? toggles the shortcut list, Aa the settings sheet, Escape and an outside click close them", () => {
    f.key("?");
    expect(f.hidden("keys")).toBe(false);
    f.key("?");
    expect(f.hidden("keys")).toBe(true);
    f.key("?");
    f.click(f.$("[data-act=aa]"));
    expect(f.hidden("keys")).toBe(true);
    expect(f.hidden("sheet")).toBe(false);
    f.key("Escape");
    expect(f.hidden("sheet")).toBe(true);
    f.click(f.$("[data-act=help]"));
    expect(f.hidden("keys")).toBe(false);
    f.click(f.$("#art [data-i]"));
    expect(f.hidden("keys")).toBe(true);
    expect(f.posts).toEqual([]);
  });

  test("a prefs change is flushed when the page is hidden before the pause ends", () => {
    f.key("+");
    f.fire(f.win, "pagehide");
    expect(f.posts.map((p) => p.command)).toEqual(["prefs"]);
    f.advance(1000);
    expect(f.posts.map((p) => p.command)).toEqual(["prefs"]);
  });

  test("the bridge is rate limited on the sending side", () => {
    for (let i = 0; i < 25; i++) f.key("d");
    expect(f.posts.length).toBe(10);
    f.advance(1000);
    f.key("d");
    expect(f.posts.length).toBe(11);
  });
});

describe("selection and the toolbar", () => {
  beforeEach(() => {
    f = load(READING, [], {}, MD);
  });

  const at = (p: Posted | undefined): string => String(p?.args.at);

  test("a selection inside a paragraph shows the toolbar; Highlight posts N:start-end", () => {
    const t = f.text(0);
    const s = t.indexOf("paragraph");
    f.select(0, s, s + "paragraph with".length);
    expect(f.hidden("tools")).toBe(false);
    expect(f.hidden("hl")).toBe(false);
    expect(f.hidden("rm")).toBe(true);
    expect(f.posts).toEqual([]);
    f.click(f.$("#hl"));
    wellFormed(f.posts);
    expect(f.posts).toEqual([
      {
        type: "outl:command",
        command: "highlight",
        args: {
          page: ARTICLE,
          quote: "paragraph with",
          at: `0:${s}-${s + 14}`,
        },
      },
    ]);
    expect(f.hidden("tools")).toBe(true);
  });

  test("offsets count the paragraph's text through emphasis, links and bold", () => {
    const t = f.text(0);
    expect(t).toBe("First paragraph with emphasis and a link and bold words.");
    const s = t.indexOf("emphasis");
    const e = t.indexOf("words") + "words".length;
    f.select(0, s, e);
    f.key("h");
    expect(f.posts).toHaveLength(1);
    expect(at(f.posts[0])).toBe(`0:${s}-${e}`);
    expect(t.slice(s, e)).toBe(f.posts[0]?.args.quote as string);
    expect(parseAt(at(f.posts[0]))).toEqual({ para: 0, start: s, end: e });
  });

  test("a selection that starts and ends inside different inline elements", () => {
    const t = f.text(0);
    const emp = f.$("#art em").firstChild as Node;
    const bold = f.$("#art strong").firstChild as Node;
    const r = f.doc.createRange();
    r.setStart(emp, 2);
    r.setEnd(bold, 2);
    f.selectRange(r);
    f.key("h");
    const s = t.indexOf("emphasis") + 2;
    const e = t.indexOf("bold") + 2;
    expect(at(f.posts[0])).toBe(`0:${s}-${e}`);
    expect(f.posts[0]?.args.quote).toBe(t.slice(s, e));
  });

  test("surrounding whitespace is trimmed off the range and the quote", () => {
    const t = f.text(0);
    const s = t.indexOf("emphasis");
    f.select(0, s - 1, s + "emphasis".length + 1);
    f.key("h");
    expect(f.posts[0]?.args).toEqual({
      page: ARTICLE,
      quote: "emphasis",
      at: `0:${s}-${s + 8}`,
    });
  });

  test("offsets are UTF-16 code units: a surrogate pair counts two", () => {
    const t = f.text(2);
    expect(t.startsWith("😀 smile")).toBe(true);
    f.select(2, 3, 8);
    f.key("h");
    expect(f.posts[0]?.args).toEqual({
      page: ARTICLE,
      quote: "smile",
      at: "2:3-8",
    });
    expect(t.slice(3, 8)).toBe("smile");
  });

  test("a selection across paragraphs is cut at the end of the first one", () => {
    const t = f.text(0);
    f.selectAcross(0, t.indexOf("bold"), 1, 5);
    expect(f.hidden("tools")).toBe(false);
    f.key("h");
    expect(f.posts[0]?.args).toEqual({
      page: ARTICLE,
      quote: "bold words.",
      at: `0:${t.indexOf("bold")}-${t.length}`,
    });
  });

  test("a collapsed or empty selection hides the toolbar", () => {
    f.select(0, 6, 15);
    expect(f.hidden("tools")).toBe(false);
    f.clearSelection();
    expect(f.hidden("tools")).toBe(true);
    f.select(0, 6, 7);
    f.select(0, 5, 6); // a single space: nothing left once trimmed
    expect(f.hidden("tools")).toBe(true);
    expect(f.posts).toEqual([]);
  });

  test("a selection outside the article body does nothing", () => {
    const r = f.doc.createRange();
    r.selectNodeContents(f.$("h1.title"));
    f.selectRange(r);
    expect(f.hidden("tools")).toBe(true);
  });

  test("the toolbar waits for the selection to settle", () => {
    const r = f.doc.createRange();
    r.setStart(f.$("#art p").firstChild as Node, 0);
    r.setEnd(f.$("#art p").firstChild as Node, 5);
    f.win.getSelection().addRange(r as never);
    f.fire(f.doc, "selectionchange");
    f.advance(249);
    expect(f.hidden("tools")).toBe(true);
    f.advance(1);
    expect(f.hidden("tools")).toBe(false);
  });

  test("Note on a selection: highlight now, note after the reload", () => {
    f.select(0, 6, 15);
    f.click(f.$("[data-act=note]"));
    expect(f.hidden("nf")).toBe(false);
    const input = f.$<HTMLInputElement>("#ni");
    input.value = "a thought";
    f.click(f.$("[data-act=add]"));
    expect(f.posts.map((p) => p.command)).toEqual(["highlight"]);
    expect(at(f.posts[0])).toBe("0:6-15");
    const g = new Frame(richHtml(READING, [{ id: "b1", at: "0:6-15" }], MD), {
      name: f.win.name,
      now: f.now + 500,
    });
    expect(g.posts).toEqual([
      {
        type: "outl:command",
        command: "note",
        args: { page: ARTICLE, highlight: "b1", text: "a thought" },
      },
    ]);
  });

  test("a click on a paragraph opens the toolbar for all of it; Highlight posts N; a second click closes it", () => {
    const p = f.all("#art [data-i]")[1] as Element;
    f.click(p);
    expect(f.hidden("tools")).toBe(false);
    expect(f.all("#art .cur").map((e) => e.getAttribute("data-i"))).toEqual([
      "1",
    ]);
    f.click(p);
    expect(f.hidden("tools")).toBe(true);
    f.click(p);
    f.click(f.$("#hl"));
    expect(f.posts[0]?.args).toEqual({
      page: ARTICLE,
      quote: "Second paragraph, plain.",
      at: "1",
    });
  });

  test("a click outside the article closes the toolbar", () => {
    f.click(f.all("#art [data-i]")[1] as Element);
    f.click(f.$("h1.title"));
    expect(f.hidden("tools")).toBe(true);
  });
});

describe("existing highlights", () => {
  beforeEach(() => {
    f = load(
      READING,
      [
        {
          id: "h1",
          at: "0:6-15",
          quote: "paragraph",
          notes: ["first note", "second <b>note</b>"],
        },
      ],
      {},
      MD,
    );
  });

  test("the highlight is a mark; clicking it shows its notes and Remove", () => {
    const m = f.$("mark[data-h=h1]");
    expect(m.textContent).toBe("paragraph");
    f.click(m);
    expect(f.hidden("tools")).toBe(false);
    expect(f.hidden("rm")).toBe(false);
    expect(f.hidden("hl")).toBe(true);
    expect(f.hidden("notes")).toBe(false);
    expect(f.all("#notes p").map((p) => p.textContent)).toEqual([
      "first note",
      "second <b>note</b>",
    ]);
    expect(f.all("#notes b")).toEqual([]);
    f.click(f.$("#rm"));
    expect(f.posts).toEqual([
      {
        type: "outl:command",
        command: "remove-highlight",
        args: { page: ARTICLE, highlight: "h1" },
      },
    ]);
    wellFormed(f.posts);
  });

  test("selecting exactly the highlighted range opens it in remove mode", () => {
    f.select(0, 6, 15);
    expect(f.hidden("rm")).toBe(false);
    expect(f.hidden("hl")).toBe(true);
    f.click(f.$("#rm"));
    expect(f.posts[0]?.command).toBe("remove-highlight");
  });

  test("h on a selection that is already a highlight does not post it again", () => {
    f.select(0, 6, 15);
    f.key("h");
    expect(f.posts).toEqual([]);
  });

  test("a note on an existing highlight posts straight to it", () => {
    f.click(f.$("mark[data-h=h1]"));
    f.click(f.$("[data-act=note]"));
    f.$<HTMLInputElement>("#ni").value = "third";
    f.key("Enter", f.$("#ni"));
    expect(f.posts).toEqual([
      {
        type: "outl:command",
        command: "note",
        args: { page: ARTICLE, highlight: "h1", text: "third" },
      },
    ]);
  });
});

describe("limits of what is posted", () => {
  test("a whole-paragraph highlight of a very long paragraph stays small and is accepted by the host", () => {
    f = load(READING, [], {}, "x".repeat(10) + "\n\n" + "漢".repeat(5000));
    f.key("j");
    f.key("j");
    f.key("h");
    expect(f.posts).toHaveLength(1);
    wellFormed(f.posts);
    expect((f.posts[0]?.args.quote as string).length).toBeLessThanOrEqual(2000);
  });

  test("a selection is capped at 4000 units", () => {
    f = load(READING, [], {}, "漢".repeat(5000));
    f.select(0, 0, 4500);
    f.key("h");
    expect(f.posts[0]?.args.at).toBe("0:0-4000");
    expect((f.posts[0]?.args.quote as string).length).toBe(2000);
    wellFormed(f.posts);
  });
});

describe("progress", () => {
  // 2600px document, 600px window: 2000px of scroll, 20px a point.
  const open = (
    over: Record<string, string> = READING,
    opts: FrameOptions = {},
  ): Frame => load(over, [], { scrollHeight: 2600, ...opts });
  const steps = (posts: readonly Posted[]) =>
    posts.map((p) => Math.floor((p.args.value as number) / 10));

  test("scrolling paints the bar at once but posts only on a new 10-point step", () => {
    f = open();
    f.scroll(100); // 5%
    expect(f.$("#fill").style.width).toBe("5%");
    expect(f.$("#bar").getAttribute("aria-valuenow")).toBe("5");
    expect(f.posts).toEqual([]);
    f.scroll(260); // 13%
    expect(f.$("#fill").style.width).toBe("13%");
    expect(f.posts).toEqual([
      {
        type: "outl:command",
        command: "progress",
        args: { page: ARTICLE, value: 13 },
      },
    ]);
    f.advance(2000);
    f.scroll(380); // 19%: the same step
    f.advance(2000);
    expect(f.posts).toHaveLength(1);
  });

  test("the label counts down the words left", () => {
    f = open();
    const before = f.$("#left").textContent;
    f.scroll(1900); // 95%
    expect(f.$("#left").textContent).not.toBe(before);
    f.scroll(2000);
    expect(f.$("#left").textContent).toBe("Finished");
  });

  test("a second step inside the same second waits for the second to pass", () => {
    f = open();
    f.scroll(300); // 15%
    expect(f.posts).toHaveLength(1);
    f.advance(100);
    f.scroll(700); // 35%, 116ms later
    expect(f.posts).toHaveLength(1);
    f.advance(800);
    expect(f.posts).toHaveLength(1);
    f.advance(200);
    expect(f.posts).toHaveLength(2);
    expect(f.posts[1]?.args.value).toBe(35);
    expect(
      (f.times[1] as number) - (f.times[0] as number),
    ).toBeGreaterThanOrEqual(1000);
  });

  test("a continuous scroll to the end: at most one post a second, one per step, ending on the last value", () => {
    f = open();
    const start = f.now;
    for (let y = 0; y <= 2000; y += 20) f.scroll(y);
    f.advance(5000);
    wellFormed(f.posts);
    expect(f.posts.length).toBeGreaterThan(0);
    expect(f.posts.length).toBeLessThanOrEqual(
      Math.ceil((f.times.at(-1)! - start) / 1000) + 1,
    );
    for (let i = 1; i < f.posts.length; i++) {
      expect(
        (f.times[i] as number) - (f.times[i - 1] as number),
      ).toBeGreaterThanOrEqual(1000);
      expect(steps(f.posts)[i]).toBeGreaterThan(
        steps(f.posts)[i - 1] as number,
      );
    }
    expect(f.posts.at(-1)?.args.value).toBe(100);
    expect(f.pending).toBe(0);
  });

  test("scrolling back down a step posts the lower value", () => {
    f = open({ reading: "reading", progress: "50" });
    expect(f.win.scrollY).toBe(1000);
    f.scroll(300);
    expect(f.posts.map((p) => p.args.value)).toEqual([15]);
  });

  test("an article that fits the window never posts progress", () => {
    f = load(READING, [], { scrollHeight: 604 });
    f.scroll(30);
    f.advance(5000);
    expect(f.posts).toEqual([]);
  });

  test("a finished article is never posted", () => {
    f = open({ reading: "done", progress: "100" });
    f.scroll(100);
    f.advance(5000);
    f.fire(f.win, "pagehide");
    expect(f.posts).toEqual([]);
  });

  test("nothing is posted while a selection is open; it follows when the selection is gone", () => {
    f = load(READING, [], { scrollHeight: 2600 }, MD);
    f.select(0, 6, 15);
    f.scroll(800); // 40%
    f.advance(1400);
    expect(f.posts).toEqual([]);
    f.clearSelection();
    f.advance(1500);
    expect(f.posts.map((p) => p.args.value)).toEqual([40]);
  });

  test("nothing is posted while a note is being typed, nor while a preference change is pending", () => {
    f = open();
    f.key("j");
    f.key("n");
    f.scroll(800);
    f.advance(4000);
    expect(f.posts).toEqual([]);
    f.key("Escape");
    f.advance(1500);
    expect(f.posts.map((p) => p.command)).toEqual(["progress"]);

    f = open();
    f.key("+");
    f.scroll(800);
    expect(f.posts).toEqual([]);
    f.advance(400);
    expect(f.posts.map((p) => p.command)).toEqual(["prefs"]);
    f.advance(1500);
    expect(f.posts.map((p) => p.command)).toEqual(["prefs", "progress"]);
  });

  test("pagehide posts the last position as final, once", () => {
    f = open();
    f.scroll(100); // 5%: below a step
    expect(f.posts).toEqual([]);
    f.fire(f.win, "pagehide");
    expect(f.posts).toEqual([
      {
        type: "outl:command",
        command: "progress",
        args: { page: ARTICLE, value: 5, final: true },
      },
    ]);
  });

  test("hiding the document flushes too; showing it does not", () => {
    f = open();
    f.scroll(100);
    const state = (v: string) =>
      Object.defineProperty(f.doc, "visibilityState", { configurable: true, get: () => v });
    state("visible");
    f.fire(f.doc, "visibilitychange");
    expect(f.posts).toEqual([]);
    state("hidden");
    f.fire(f.doc, "visibilitychange");
    expect(f.posts).toEqual([{ type: "outl:command", command: "progress", args: { page: ARTICLE, value: 5, final: true } }]);
  });

  test("the stored progress is the fallback: the frame scrolls there and posts nothing", () => {
    f = open({ reading: "reading", progress: "40" });
    expect(f.win.scrollY).toBe(800);
    f.advance(10_000);
    expect(f.posts).toEqual([]);
  });

  test("a reload keeps scroll and focus, and does not start a post loop", () => {
    f = open();
    f.scroll(800);
    f.key("j");
    f.key("j");
    f.advance(1500);
    f.key("d");
    expect(f.posts.map((p) => p.command)).toEqual(["progress", "done"]);
    const saved = JSON.parse(f.win.name) as { s: string; y: number; c: number };
    expect(saved).toMatchObject({ s: ARTICLE, y: f.win.scrollY });

    // The host applied "done" and re-rendered: the new document is `done`, progress 40.
    let g = new Frame(richHtml({ reading: "done", progress: "40" }, []), {
      name: f.win.name,
      now: f.now + 600,
      scrollHeight: 2600,
    });
    expect(g.win.scrollY).toBe(saved.y);
    expect(g.all("#art .cur").map((e) => e.getAttribute("data-i"))).toEqual([
      String(saved.c),
    ]);
    g.advance(20_000);
    expect(g.posts).toEqual([]);

    // Same, with a reading page whose stored progress already caught up.
    g = new Frame(richHtml({ reading: "reading", progress: "40" }, []), {
      name: f.win.name,
      now: f.now + 600,
      scrollHeight: 2600,
    });
    g.scroll(800);
    g.advance(20_000);
    expect(g.posts).toEqual([]);
    expect(g.pending).toBe(0);
  });

  test("a saved view older than 30 seconds, or of another page, is ignored", () => {
    f = open();
    f.scroll(800);
    f.key("d");
    const stale = new Frame(richHtml(READING, []), {
      name: f.win.name,
      now: f.now + 31_000,
      scrollHeight: 2600,
    });
    expect(stale.win.scrollY).toBe(0);
    const other = new Frame(richHtml(READING, []), {
      name: JSON.stringify({ ...JSON.parse(f.win.name), s: "other" }),
      now: f.now + 600,
      scrollHeight: 2600,
    });
    expect(other.win.scrollY).toBe(0);
    const junk = new Frame(richHtml(READING, []), {
      name: "not json",
      now: f.now + 600,
      scrollHeight: 2600,
    });
    expect(junk.win.scrollY).toBe(0);
  });
});

describe("contract with the command handlers", () => {
  /** A host context holding the demo article, and the frame's posts replayed through the real handlers. */
  function host(
    hl: HighlightSeed[] = [],
    props: Record<string, string> = READING,
  ) {
    const page = demoPage(props, hl);
    const fake = fakeCtx({
      pages: [
        { slug: page.slug, title: page.title, kind: "page", props: page.props },
      ],
      blocks: page.blocks,
    });
    registerCommands(fake.ctx as PluginContext);
    const replay = (posts: readonly Posted[]) =>
      posts.forEach((p) => fake.handlers.get(p.command)?.(p.args));
    return { fake, replay };
  }

  test("every command the frame can post is registered and accepted without a complaint", () => {
    const { fake, replay } = host([{ id: "h9", at: "3", quote: "q" }]);
    f = load(READING, [{ id: "h9", at: "3", quote: "q" }], {
      scrollHeight: 2600,
    });
    f.key("j");
    f.key("h"); // highlight, whole paragraph 0
    f.advance(120);
    f.key("j");
    f.key("j");
    f.key("j");
    f.key("n");
    f.$<HTMLInputElement>("#ni").value = "a note";
    f.key("Enter", f.$("#ni")); // note on the existing highlight of paragraph 3
    f.advance(120);
    f.key("d");
    f.advance(120);
    f.key("u");
    f.advance(120);
    f.key("+");
    f.advance(400);
    f.scroll(1000);
    f.advance(1200);
    f.click(f.$("mark[data-h=h9]") as Element);
    f.click(f.$("#rm"));
    const posted = f.take();
    expect(new Set(posted.map((p) => p.command))).toEqual(
      new Set([
        "highlight",
        "note",
        "done",
        "set-reading",
        "prefs",
        "progress",
        "remove-highlight",
      ]),
    );
    wellFormed(posted);
    replay(posted);
    expect(fake.notes).toEqual([]);
    const w = fake.writes;
    expect(w).toContainEqual({ op: "blockAppendTree", parent: "h9", tree: [{ text: "a note" }] });
    expect(w).toContainEqual({ op: "delete", id: "h9" });
    expect(w).toContainEqual({ op: "setProp", slug: ARTICLE, key: "reading", value: "done" });
    expect(w).toContainEqual({ op: "setProp", slug: ARTICLE, key: "reading", value: "unread" });
    expect(w.some((x) => x.op === "storage" && x.key === "prefs")).toBe(true);
    expect(w.some((x) => x.op === "appendTree" && x.slug === ARTICLE)).toBe(true);
    expect(w.some((x) => x.op === "setProp" && x.key === "progress")).toBe(true);
  });

  test("a long-paragraph highlight, a trimmed selection and an emoji selection are accepted by the host", () => {
    const { fake, replay } = host();
    f = load(READING, [], {}, `${"漢字 ".repeat(1500)}\n\n${MD}`);
    f.key("j");
    f.key("h");
    f.advance(120);
    f.select(2, 0, 12);
    f.key("h");
    f.advance(120);
    f.select(3, 3, 8);
    f.key("h");
    const posted = f.take();
    expect(posted.map((p) => p.command)).toEqual([
      "highlight",
      "highlight",
      "highlight",
    ]);
    replay(posted);
    expect(fake.notes).toEqual([]);
    expect(fake.writes.filter((w) => w.op === "appendTree")).toHaveLength(3);
  });
});
