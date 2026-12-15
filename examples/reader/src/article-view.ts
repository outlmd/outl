/**
 * The article page view: a quiet reading column on the GUI clients, a plain
 * text document everywhere else.
 *
 * The rich document is one string. Every piece of page data (title, site,
 * article text, quotes, notes) goes through `escapeHtml` or through the JSON
 * block the frame script reads, with `<` escaped, so no page text is ever
 * interpolated into script. The document opens with a bare `<!doctype html>`,
 * `<html>` and `<head>` so the host can put its policy inside the head
 * without pushing the doctype out of first place.
 */

import type { PageViewPage, PageViewResult, PluginContext } from "@outl/plugin-sdk";
import { formatAt } from "./at";
import { FRAME_JS } from "./article-frame";
import {
  MISSING_NOTE,
  articleText,
  failedHint,
  readHighlights,
  inReadingOrder,
  leftLabel,
  loadArticle,
  wordCount,
  type Loaded,
} from "./article-text";
import { renderMarkdown } from "./markdown";
import type { Mark } from "./paint";
import { SIZE_RANGE, WIDTH_RANGE, readPrefs } from "./prefs";
import { K, escapeHtml as esc, hostOf, minutesFor, progressOf, prop, stateOf, titleOf } from "./props";
import { articleCss, themeCss } from "./style";

const STATE_LABEL = { unread: "Unread", reading: "Reading", done: "Done" } as const;
const THEME_LABEL = { auto: "Auto", light: "Light", dark: "Dark", sepia: "Sepia" } as const;

const KEYS: [string, string][] = [
  ["j / k", "next / previous paragraph"],
  ["h", "highlight the paragraph or selection"],
  ["n", "add a note"],
  ["d / u", "mark done / unread"],
  ["+ / -", "text size"],
  ["?", "this list"],
  ["Esc", "close"],
];

/** JSON that is safe inside a `<script>` element: no `<`, `>`, `&` or line separators. */
export function jsonForScript(v: unknown): string {
  return JSON.stringify(v)
    .replace(/</g, "\\u003c")
    .replace(/>/g, "\\u003e")
    .replace(/&/g, "\\u0026")
    .replace(/\u2028/g, "\\u2028")
    .replace(/\u2029/g, "\\u2029");
}

function body(article: Loaded, marks: ReadonlyMap<number, readonly Mark[]>, title: string): { html: string; paragraphs: string[] } {
  if (article.kind === "ok") return renderMarkdown(article.md, marks, { title });
  if (article.kind === "missing") return { html: `<div class="note">${esc(MISSING_NOTE)}</div>`, paragraphs: [] };
  return {
    html: `<div class="note">${esc(failedHint(article.url))}<br><small>${esc(article.error)}</small></div>`,
    paragraphs: [],
  };
}

function marksByParagraph(blocks: PageViewPage["blocks"]): Map<number, Mark[]> {
  const map = new Map<number, Mark[]>();
  // Block order: when two highlights overlap, the one saved first owns the text.
  for (const h of readHighlights(blocks)) {
    const list = map.get(h.at.para) ?? [];
    list.push({ id: h.id, start: h.at.start, end: h.at.end });
    map.set(h.at.para, list);
  }
  return map;
}

function buttons(group: [string, string, string?][]): string {
  return group.map(([pref, label, aria]) => `<button data-pref="${pref}"${aria ? ` aria-label="${aria}"` : ""}>${label}</button>`).join("");
}

function sheets(): string {
  const themes = (Object.keys(THEME_LABEL) as (keyof typeof THEME_LABEL)[]).map((t): [string, string] => [`theme:${t}`, THEME_LABEL[t]]);
  const keys = KEYS.map(([k, v]) => `<dt>${esc(k)}</dt><dd>${esc(v)}</dd>`).join("");
  return `<div id="tools" hidden role="toolbar" aria-label="Highlight tools">
<div id="notes" hidden></div>
<div class="btns"><button id="hl" data-act="highlight">Highlight</button><button data-act="note">Note</button><button id="rm" data-act="remove" hidden>Remove</button></div>
<div id="nf" class="nf" hidden><input id="ni" maxlength="1000" placeholder="Add a note" aria-label="Note" enterkeyhint="done" autocomplete="off"><button data-act="add">Add</button></div>
</div>
<div id="sheet" hidden role="dialog" aria-label="Text and theme">
<div class="grp">${buttons(themes)}</div>
<div class="grp"><span>Text size</span>${buttons([["size:-1", "A-", "Smaller text"], ["size:1", "A+", "Larger text"]])}</div>
<div class="grp"><span>Width</span>${buttons([["width:-4", "-", "Narrower"], ["width:4", "+", "Wider"]])}</div>
</div>
<div id="keys" hidden role="dialog" aria-label="Keyboard shortcuts"><dl>${keys}</dl></div>
<div id="msg" hidden role="status"></div>`;
}

function richView(page: PageViewPage, ctx: PluginContext): PageViewResult {
  const prefs = readPrefs(ctx);
  const state = stateOf(page.props);
  const progress = progressOf(page.props);
  const article = loadArticle(page, ctx);
  const highlights = inReadingOrder(readHighlights(page.blocks));
  const title = titleOf(page);
  const { html, paragraphs } = body(article, marksByParagraph(page.blocks), title);
  const words = wordCount(paragraphs);
  const site = (prop(page.props, K.site) ?? "").trim() || hostOf(prop(page.props, K.url) ?? "");
  const meta = [site, prop(page.props, K.author), prop(page.props, K.saved), words > 0 ? `${minutesFor(words)} min read` : ""]
    .map((s) => (s ?? "").trim())
    .filter((s) => s !== "");
  const doneBtn =
    state === "done"
      ? '<button data-act="unread">Mark unread</button>'
      : '<button data-act="done">Mark done</button>';
  const data = {
    page: page.slug,
    state,
    progress,
    words,
    prefs,
    limits: { size: [SIZE_RANGE.min, SIZE_RANGE.max], width: [WIDTH_RANGE.min, WIDTH_RANGE.max] },
    hl: highlights.map((h) => ({ id: h.id, at: formatAt(h.at), quote: h.quote, notes: h.notes })),
  };
  const doc = `<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<title>${esc(title)}</title>
<style>${themeCss(prefs)}
${articleCss()}</style>
</head>
<body class="theme-${prefs.theme}" data-theme="${prefs.theme}" data-state="${state}" data-progress="${progress}">
<div id="bar" role="progressbar" aria-label="Reading progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${progress}"><i id="fill" style="width:${progress}%"></i></div>
<div id="top"><span class="chip">${STATE_LABEL[state]}</span><span id="left">${words > 0 ? esc(state === "done" ? "Finished" : leftLabel(words, progress)) : ""}</span><span class="sp"></span><button data-act="aa" aria-label="Text size and theme">Aa</button><button data-act="help" aria-label="Keyboard shortcuts">?</button></div>
<main id="col">
<header>
<h1 class="title">${esc(title)}</h1>
<p class="meta">${meta.map(esc).join(" &middot; ")}</p>
${doneBtn}
</header>
<article id="art">${html}</article>
${article.kind === "ok" && state !== "done" ? '<p class="end"><button data-act="done">Mark done</button></p>' : ""}
</main>
${sheets()}
<script type="application/json" id="d">${jsonForScript(data)}</script>
<script>${FRAME_JS}</script>
</body>
</html>`;
  return { kind: "rich", html: doc };
}

/** The page view of one article: rich on GUI clients, text when `page.form === "text"`. */
export function articleView(page: PageViewPage, ctx: PluginContext): PageViewResult {
  if (page.form === "text") return articleText(page, ctx);
  return richView(page, ctx);
}
