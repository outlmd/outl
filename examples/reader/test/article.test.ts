import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import type { Block, PageViewPage, PluginContext, Props } from "@outl/plugin-sdk";
import { articleView, jsonForScript } from "../src/article-view";
import { FRAME_JS } from "../src/article-frame";
import {
  articleText,
  failedHint,
  leftLabel,
  loadArticle,
  MISSING_NOTE,
  UNREADABLE_NOTE,
  UNSUPPORTED_NOTE,
} from "../src/article-text";
import { articleCss, themeCss } from "../src/style";
import { DEFAULT_PREFS } from "../src/prefs";
import { block, fakeCtx } from "./fake-ctx";

const ASSET = `assets/${"a".repeat(64)}.md`;
const MD = "# Heading\n\nFirst paragraph of the article.\n\nSecond paragraph with a [link](http://e.x).\n\n- item one\n- item two\n";

type Read = (path: string) => string | null;

function ctxWith(read: Read, store: Record<string, unknown> = {}): { ctx: PluginContext } {
  const f = fakeCtx();
  for (const [k, v] of Object.entries(store)) f.store.set(k, v);
  const ctx = { ...f.ctx, assets: { readText: read }, log: { info() {}, error() {}, warn() {} } };
  return { ctx: ctx as unknown as PluginContext };
}

function pageOf(props: Props, blocks: Block[] = [], over: Partial<PageViewPage> = {}): PageViewPage {
  return { slug: "my-article", title: "Fallback title", kind: "page", props: { type: "article", reading: "reading", asset: ASSET, ...props }, blocks, form: "rich", ...over };
}

function rich(p: PageViewPage, ctx: PluginContext): string {
  const r = articleView(p, ctx);
  if (r === null || r.kind !== "rich") throw new Error("expected a rich view");
  return r.html;
}

const withArticle = (): PluginContext => ctxWith((path) => (path === ASSET ? MD : null)).ctx;
const hl = (id: string, text: string, at: string): Block => block(id, "my-article", text, { at });

describe("rich view", () => {
  test("renders the article with a progress marker and the title", () => {
    const html = rich(pageOf({ title: "A calm read", site: "Example", author: "Ada", progress: "42" }), withArticle());
    expect(html.startsWith("<!doctype html>\n<html>\n<head>")).toBe(true);
    expect(html).toContain('data-progress="42"');
    expect(html).toContain('<h1 class="title">A calm read</h1>');
    expect(html).toContain("Example &middot; Ada");
    expect(html).toContain('<p data-i="1">First paragraph of the article.</p>');
    expect(html).toContain("min read");
    expect(html).toContain("min left");
    expect(html).toContain("Reading");
    expect(html).not.toContain("href");
  });

  test("escapes the title, the metadata and everything it shows", () => {
    const evil = '<img src=x onerror=alert(1)></title><script>alert(2)</script>';
    const html = rich(pageOf({ title: evil, site: evil, author: evil, saved: evil }), withArticle());
    expect(html).not.toContain("<img");
    expect(html).not.toContain("alert(2)</script>");
    expect(html.match(/<script/g)?.length).toBe(2);
    expect(html).toContain("&lt;img src=x onerror=alert(1)&gt;");
  });

  test("page data reaches the frame only through the json block, with < escaped", () => {
    const quote = "</script><script>alert(1)</script>";
    const blocks = [hl("h1", `> ${quote}`, "1:0-5"), block("n1", "my-article", 'note "x" </script>', undefined, "h1")];
    const html = rich(pageOf({}, blocks), withArticle());
    const m = /<script type="application\/json" id="d">([\s\S]*?)<\/script>/.exec(html);
    expect(m).not.toBeNull();
    const json = m?.[1] ?? "";
    expect(json).not.toContain("<");
    const data = JSON.parse(json) as { page: string; state: string; progress: number; hl: { id: string; at: string; quote: string; notes: string[] }[] };
    expect(data.page).toBe("my-article");
    expect(data.hl).toEqual([{ id: "h1", at: "1:0-5", quote, notes: ['note "x" </script>'] }]);
    expect(html.match(/<script/g)?.length).toBe(2);
  });

  test("a highlight is painted in place as a mark carrying its block id", () => {
    const blocks = [hl("blk-1", "> First", "1:0-5"), hl("blk-2", "> item two", "4")];
    const html = rich(pageOf({}, blocks), withArticle());
    expect(html).toContain('<p data-i="1"><mark data-h="blk-1">First</mark> paragraph of the article.</p>');
    expect(html).toContain('<mark data-h="blk-2">item two</mark>');
  });

  test("a block that is not a highlight is not painted", () => {
    const blocks = [block("x", "my-article", "> quote without position"), block("y", "my-article", "plain", { at: "1" })];
    expect(rich(pageOf({}, blocks), withArticle())).not.toContain("<mark");
  });

  test("an overlapping pair is painted the same way whatever the page order of the other blocks", () => {
    const a = hl("a", "> First", "1:0-5");
    const b = hl("b", "> rst par", "1:2-9");
    const html = rich(pageOf({}, [a, b]), withArticle());
    expect(html).toContain('<mark data-h="a">First</mark><mark data-h="b"> par</mark>');
  });

  test("the theme and size come from the stored preferences", () => {
    const { ctx } = ctxWith(() => MD, { prefs: { theme: "sepia", size: 23, width: 58 } });
    const html = rich(pageOf({}), ctx);
    expect(html).toContain('class="theme-sepia"');
    expect(html).toContain('data-theme="sepia"');
    expect(html).toContain("--size:23px");
    expect(html).toContain("--width:58ch");
    expect(html).toContain("prefers-color-scheme");
  });

  test("defaults when nothing is stored", () => {
    const html = rich(pageOf({}), withArticle());
    expect(html).toContain('class="theme-auto"');
    expect(html).toContain(`--size:${DEFAULT_PREFS.size}px`);
  });

  test("a done article offers to be marked unread", () => {
    const html = rich(pageOf({ reading: "done", progress: "100" }), withArticle());
    expect(html).toContain('data-act="unread"');
    expect(html).not.toContain('data-act="done"');
    expect(html).toContain("Finished");
  });

  test("a missing asset is a calm note, not an error", () => {
    for (const read of [() => null, () => { throw new Error("refused"); }] as Read[]) {
      const html = rich(pageOf({}), ctxWith(read).ctx);
      expect(html).toContain(MISSING_NOTE);
      expect(html).toContain('id="art"');
    }
    expect(rich(pageOf({ asset: "" }), withArticle())).toContain(MISSING_NOTE);
  });

  test("a failed capture says how to save the link again and fetches nothing", () => {
    let reads = 0;
    const { ctx } = ctxWith(() => { reads++; return MD; });
    const html = rich(pageOf({ error: "timed out <b>", url: "https://e.x/a?b=1", asset: "" }), ctx);
    expect(html).toContain("outl capture --read");
    expect(html).toContain("timed out &lt;b&gt;");
    expect(html).not.toContain("<b>");
    expect(reads).toBe(0);
  });

  test("the text form is chosen by the host, not guessed", () => {
    const r = articleView(pageOf({}, [], { form: "text" }), withArticle());
    expect(r?.kind).toBe("text");
  });
});

describe("the frame script", () => {
  test("parses, is self-contained and cannot close its own element", () => {
    expect(() => new Function(FRAME_JS)).not.toThrow();
    expect(FRAME_JS).not.toContain("</");
    expect(FRAME_JS).not.toMatch(/\b(fetch|XMLHttpRequest|WebSocket|eval|importScripts|localStorage|sessionStorage)\b/);
    expect(FRAME_JS).not.toMatch(/https?:/);
  });

  test("it only asks for commands the manifest declares, with the bridge message shape", () => {
    const manifest = JSON.parse(readFileSync(new URL("../plugin.json", import.meta.url), "utf8")) as { contributes: { commands: { id: string }[] } };
    const declared = new Set(manifest.contributes.commands.map((c) => c.id));
    const used = new Set([...FRAME_JS.matchAll(/send\("([a-z-]+)"/g)].map((m) => m[1]));
    expect([...used].sort()).toEqual(["done", "highlight", "note", "progress", "prefs", "remove-highlight", "set-reading"].sort());
    for (const c of used) expect(declared.has(c)).toBe(true);
    expect(FRAME_JS).toContain('type: "outl:command"');
  });

  test("the document carries it once, inline, after the data", () => {
    const html = rich(pageOf({}), withArticle());
    expect(html.indexOf('id="d"')).toBeLessThan(html.indexOf(FRAME_JS));
    expect(html).not.toMatch(/<(link|img|iframe|script)[^>]* src=/);
  });
});

describe("helpers", () => {
  test("jsonForScript escapes what could end a script element", () => {
    const out = jsonForScript({ a: "</script><!--&\u2028\u2029" });
    expect(out).not.toMatch(/[<>&\u2028\u2029]/);
    expect(JSON.parse(out)).toEqual({ a: "</script><!--&\u2028\u2029" });
  });

  test("the minutes left label counts only the unread part", () => {
    expect(leftLabel(2300, 0)).toBe("10 min left");
    expect(leftLabel(2300, 50)).toBe("5 min left");
    expect(leftLabel(2300, 99)).toBe("Under 1 min left");
    expect(leftLabel(2300, 100)).toBe("Finished");
  });

  test("failedHint quotes the url for a shell", () => {
    expect(failedHint("https://e.x/a")).toContain("outl capture --read 'https://e.x/a'");
    expect(failedHint("https://e.x/it's")).toContain("'https://e.x/it'\\''s'");
    expect(failedHint("")).toContain("<url>");
  });

  test("the top bar is opaque, ruled and under the progress line", () => {
    const css = articleCss();
    const top = /#top\{([^}]*)\}/.exec(css)?.[1] ?? "";
    const bar = /#bar\{([^}]*)\}/.exec(css)?.[1] ?? "";
    expect(top).toContain("background:var(--bg)");
    expect(top).not.toContain("opacity");
    expect(top).toContain("var(--rule)");
    const z = (rule: string) => Number(/z-index:(\d+)/.exec(rule)?.[1]);
    expect(z(bar)).toBeGreaterThan(z(top));
    const pad = Number(/scroll-padding-top:(\d+)px/.exec(css)?.[1]);
    expect(pad).toBeGreaterThanOrEqual(47);
  });

  test("themeCss defines light, dark and sepia, and the size and width", () => {
    const css = themeCss({ theme: "auto", size: 21, width: 60 });
    for (const v of ["--bg", "--fg", "--muted", "--rule", "--accent", "--mark"]) expect(css).toContain(v);
    expect(css).toContain('[data-theme="sepia"]');
    expect(css).toContain('[data-theme="dark"]');
    expect(css).toContain("@media (prefers-color-scheme:dark)");
    expect(css).toContain("--size:21px");
    expect(css).toContain("--width:60ch");
    // A forced theme is the first rule, with no media query deciding for it.
    const forced = themeCss({ theme: "dark", size: 19, width: 66 });
    expect(forced.split("\n")[0]).toContain("color-scheme:dark");
    expect(forced).toContain(":root[data-theme=\"auto\"]{");
  });
});

describe("an article that cannot be shown", () => {
  const throwing = (msg: string): PluginContext =>
    ctxWith(() => { throw new Error(msg); }).ctx;
  // The host's own words: ActionError::AssetTooLarge and read_text.rs.
  const TOO_BIG = "ctx.assets.readText: asset is 3000000 bytes, over the 2097152-byte limit";
  const NOT_UTF8 = `ctx.assets.readText: ${ASSET} is not valid UTF-8`;
  const noAssets = (): PluginContext => ({ ...fakeCtx().ctx, assets: undefined }) as unknown as PluginContext;

  test("a file over the cap or not UTF-8 is unreadable, not missing", () => {
    expect(loadArticle(pageOf({}), throwing(TOO_BIG)).kind).toBe("unreadable");
    expect(loadArticle(pageOf({}), throwing(NOT_UTF8)).kind).toBe("unreadable");
  });

  test("any other refusal is still missing", () => {
    expect(loadArticle(pageOf({}), throwing("refused")).kind).toBe("missing");
    expect(loadArticle(pageOf({}), ctxWith(() => null).ctx).kind).toBe("missing");
  });

  test("a host without readText is unsupported", () => {
    expect(loadArticle(pageOf({}), noAssets()).kind).toBe("unsupported");
    const bare = { ...fakeCtx().ctx, assets: {} } as unknown as PluginContext;
    expect(loadArticle(pageOf({}), bare).kind).toBe("unsupported");
  });

  test("each state has its own text in both views", () => {
    const cases: [PluginContext, string][] = [
      [throwing(TOO_BIG), UNREADABLE_NOTE],
      [noAssets(), UNSUPPORTED_NOTE],
      [ctxWith(() => null).ctx, MISSING_NOTE],
    ];
    for (const [ctx, note] of cases) {
      const html = rich(pageOf({}), ctx);
      const r = articleText(pageOf({}), ctx);
      const text = r !== null && r.kind === "text" ? r.content : "";
      for (const out of [html.replace(/&amp;/g, "&"), text]) {
        expect(out).toContain(note);
        for (const other of [UNREADABLE_NOTE, UNSUPPORTED_NOTE, MISSING_NOTE])
          if (other !== note) expect(out).not.toContain(other);
      }
    }
  });
});

describe("highlight quotes are shown as the article wrote them", () => {
  test("the code spans written for safety are not shown", () => {
    const blocks = [hl("h1", "> see `[[x]]` and `#tag`", "1:0-5")];
    const html = rich(pageOf({}, blocks), withArticle());
    expect(html).toContain("see [[x]] and #tag");
    expect(html).not.toContain("`");
    const r = articleText(pageOf({}, blocks), withArticle());
    expect(r !== null && r.kind === "text" ? r.content : "").toContain("- 1: see [[x]] and #tag");
  });
});

describe("text form", () => {
  const blocks = [
    hl("h1", "> Second paragraph", "2:0-16"),
    block("n1", "my-article", "worth   remembering", undefined, "h1"),
    hl("h2", "> First", "1:0-5"),
  ];
  const text = (p: PageViewPage, ctx = withArticle()): string => {
    const r = articleText(p, ctx);
    if (r === null || r.kind !== "text") throw new Error("expected text");
    return r.content;
  };

  test("title, metadata, state, progress, minutes, the article and the highlights", () => {
    const out = text(pageOf({ title: "A calm read", site: "Example", author: "Ada", saved: "2026-06-01", url: "https://e.x/a", progress: "40" }, blocks));
    const lines = out.split("\n");
    expect(lines[0]).toBe("A calm read");
    expect(lines[1]).toBe("===========");
    for (const l of ["Site: Example", "Author: Ada", "Saved: 2026-06-01", "URL: https://e.x/a", "State: reading", "Progress: 40%", "Reading time: 1 min"]) {
      expect(lines).toContain(l);
    }
    expect(out).toContain("Heading\n\nFirst paragraph of the article.\n\nSecond paragraph with a link.\n\nitem one\n\nitem two");
    expect(out).toContain("Highlights (2)\n- 1: First\n- 2: Second paragraph\n    worth remembering\n");
    expect(out.endsWith("\n")).toBe(true);
  });

  test("a page with no highlights has no highlights section", () => {
    expect(text(pageOf({}))).not.toContain("Highlights");
  });

  test("calm messages for a missing asset and a failed capture", () => {
    const missing = text(pageOf({}), ctxWith(() => null).ctx);
    expect(missing).toContain(MISSING_NOTE);
    expect(missing).not.toContain("Reading time");
    const failed = text(pageOf({ error: "HTTP 404", url: "https://e.x/a" }));
    expect(failed).toContain("outl capture --read 'https://e.x/a'");
    expect(failed).toContain("(HTTP 404)");
  });

  test("the view function returns this form when the host asks for text", () => {
    const r = articleView(pageOf({}, blocks, { form: "text" }), withArticle());
    expect(r?.kind === "text" && r.content.includes("Highlights (2)")).toBe(true);
  });
});

describe("a title repeated by the article", () => {
  const TITLE = "What a Good Index Card Remembers";
  const md = (h: string) => `# ${h}\n\nFirst paragraph here.\n\nSecond one.\n`;
  const ctxFor = (h: string): PluginContext => ctxWith((path) => (path === ASSET ? md(h) : null)).ctx;

  test("rich view prints it once, in the header", () => {
    const html = rich(pageOf({ title: TITLE }), ctxFor(TITLE));
    const art = html.slice(html.indexOf('<article id="art">'), html.indexOf("</article>"));
    expect(art).not.toContain("<h1");
    expect(art).not.toContain(TITLE);
    expect(html).toContain(`<h1 class="title">${TITLE}</h1>`);
    expect(art).toContain('<p data-i="1">First paragraph here.</p>');
  });

  test("rich view keeps a different first heading", () => {
    const html = rich(pageOf({ title: TITLE }), ctxFor("Introduction"));
    expect(html).toContain('<h1 data-i="0">Introduction</h1>');
  });

  test("a highlight after the dropped heading paints on the same paragraph", () => {
    const html = rich(pageOf({ title: TITLE }, [hl("h1", "> First", "1:0-5")]), ctxFor(TITLE));
    expect(html).toContain('<p data-i="1"><mark data-h="h1">First</mark> paragraph here.</p>');
  });

  test("text form prints it once and keeps the highlight index", () => {
    const r = articleText(pageOf({ title: TITLE }, [hl("h1", "> First", "1:0-5")]), ctxFor(TITLE));
    if (r === null || r.kind !== "text") throw new Error("expected text");
    expect(r.content.split(TITLE).length - 1).toBe(1);
    expect(r.content).toContain("First paragraph here.\n\nSecond one.");
    expect(r.content).toContain("- 1: First");
  });

  test("text form keeps a different first heading", () => {
    const r = articleText(pageOf({ title: TITLE }), ctxFor("Introduction"));
    expect(r?.kind === "text" && r.content.includes("Introduction\n\nFirst paragraph here.")).toBe(true);
  });
});
