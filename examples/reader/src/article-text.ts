/**
 * What every form of the article view reads from a page: the article text,
 * the highlights and their notes, the reading figures. Also the text form
 * itself, the only one the TUI and `outl plugin view` draw.
 */

import type {
  Block,
  PageViewPage,
  PageViewResult,
  PluginContext,
} from "@outl/plugin-sdk";
import { parseAt, type At } from "./at";
import { readable } from "./literal";
import { renderMarkdown } from "./markdown";
import {
  K,
  isHighlight,
  minutesFor,
  progressOf,
  prop,
  quoteOf,
  stateOf,
  titleOf,
} from "./props";

export const MISSING_NOTE =
  "This article is not on this device yet. It will show up here once sync brings it over.";

/** The saved copy exists but cannot be shown: over the host's size cap, or not UTF-8 text. */
export const UNREADABLE_NOTE =
  "This article could not be opened. The saved copy is too large or not readable text; saving the link again may help.";

/** The host predates `ctx.assets.readText`, so no saved article can be shown. */
export const UNSUPPORTED_NOTE =
  "This version of outl cannot show saved articles. Update outl to read it here.";

export type Loaded =
  | { kind: "ok"; md: string }
  | { kind: "missing" }
  | { kind: "unreadable" }
  | { kind: "unsupported" }
  | { kind: "failed"; error: string; url: string };

export interface Highlight {
  /** Block id of the highlight. */
  id: string;
  quote: string;
  at: At;
  /** Text of the child blocks of the highlight. */
  notes: string[];
}

/**
 * The host's refusals that mean "the file is here and cannot be shown", as
 * `ctx.assets.readText` words them (`ActionError::AssetTooLarge` and the
 * UTF-8 error in `outl-actions/src/asset/read_text.rs`).
 */
const UNREADABLE = /-byte limit|not valid UTF-8/;

/**
 * Read the saved article. An absent file or a refused path is a calm
 * "missing", an over-cap or non-text file is "unreadable", and a host without
 * `readText` is "unsupported". None of them throws.
 */
export function loadArticle(
  page: PageViewPage,
  ctx: Pick<PluginContext, "assets">,
): Loaded {
  const error = (prop(page.props, K.error) ?? "").trim();
  if (error !== "")
    return {
      kind: "failed",
      error,
      url: (prop(page.props, K.url) ?? "").trim(),
    };
  const path = (prop(page.props, K.asset) ?? "").trim();
  if (path === "") return { kind: "missing" };
  // An older host has `ctx.views` but not `readText`: say so instead of failing.
  if (typeof ctx.assets?.readText !== "function")
    return { kind: "unsupported" };
  try {
    const md = ctx.assets.readText(path);
    return typeof md === "string" ? { kind: "ok", md } : { kind: "missing" };
  } catch (e) {
    const why = String((e as Error)?.message ?? e);
    return UNREADABLE.test(why) ? { kind: "unreadable" } : { kind: "missing" };
  }
}

/** The calm line for an article that cannot be shown, one per reason. */
export function noteFor(
  article: Exclude<Loaded, { kind: "ok" } | { kind: "failed" }>,
): string {
  if (article.kind === "unreadable") return UNREADABLE_NOTE;
  if (article.kind === "unsupported") return UNSUPPORTED_NOTE;
  return MISSING_NOTE;
}

/** The hint shown when the capture itself failed. No fetching happens here. */
export function failedHint(url: string): string {
  const cmd =
    url === ""
      ? "outl capture --read <url>"
      : `outl capture --read '${url.replace(/'/g, "'\\''")}'`;
  return `This article could not be saved. Save the link again with: ${cmd}`;
}

/** The highlights of a page in block order (older first), each with the text of its child blocks. */
export function readHighlights(blocks: readonly Block[]): Highlight[] {
  const notes = new Map<string, string[]>();
  for (const b of blocks) {
    if (b.parent === null) continue;
    const text = b.text.trim();
    if (text !== "")
      notes.set(b.parent, [...(notes.get(b.parent) ?? []), text]);
  }
  const out: Highlight[] = [];
  for (const b of blocks) {
    if (!isHighlight(b)) continue;
    const at = parseAt(prop(b.props, K.at));
    if (at)
      out.push({
        id: b.id,
        quote: readable(quoteOf(b)),
        at,
        notes: notes.get(b.id) ?? [],
      });
  }
  return out;
}

/** Article order: by paragraph, then start. Stable, so equal positions keep block order. */
export function inReadingOrder(hs: readonly Highlight[]): Highlight[] {
  return [...hs].sort((a, b) => a.at.para - b.at.para || (a.at.start ?? -1) - (b.at.start ?? -1));
}

export function wordCount(paragraphs: readonly string[]): number {
  let n = 0;
  for (const p of paragraphs) n += p.split(/\s+/).filter(Boolean).length;
  return n;
}

/** "N min left", counting only the part not read yet. The frame script repeats this arithmetic. */
export function leftLabel(words: number, progress: number): string {
  if (progress >= 100) return "Finished";
  const m = Math.round((words * (100 - progress)) / 100 / 230);
  return m < 1 ? "Under 1 min left" : `${m} min left`;
}

function metaLines(page: PageViewPage, words: number): string[] {
  const rows: [string, string | undefined][] = [
    ["Site", prop(page.props, K.site)],
    ["Author", prop(page.props, K.author)],
    ["Saved", prop(page.props, K.saved)],
    ["URL", prop(page.props, K.url)],
  ];
  const lines = rows
    .filter(([, v]) => (v ?? "").trim() !== "")
    .map(([k, v]) => `${k}: ${(v ?? "").trim()}`);
  lines.push(
    `State: ${stateOf(page.props)}`,
    `Progress: ${progressOf(page.props)}%`,
  );
  if (words > 0) lines.push(`Reading time: ${minutesFor(words)} min`);
  return lines;
}

export function articleText(
  page: PageViewPage,
  ctx: Pick<PluginContext, "assets">,
): PageViewResult {
  const title = titleOf(page);
  const article = loadArticle(page, ctx);
  const rendered =
    article.kind === "ok"
      ? renderMarkdown(article.md, undefined, { title })
      : null;
  // A dropped title still holds index 0, so the text starts after it.
  const paragraphs = rendered
    ? rendered.paragraphs.slice(rendered.titleDropped ? 1 : 0)
    : [];
  const out = [
    title,
    "=".repeat(Math.min(Math.max(title.length, 3), 72)),
    "",
    ...metaLines(page, wordCount(paragraphs)),
    "",
  ];
  if (article.kind === "ok") out.push(paragraphs.join("\n\n"));
  else
    out.push(
      article.kind === "failed" ? failedHint(article.url) : noteFor(article),
      article.kind === "failed" ? `(${article.error})` : "",
    );
  const highlights = inReadingOrder(readHighlights(page.blocks));
  if (highlights.length > 0) {
    out.push("", `Highlights (${highlights.length})`);
    for (const h of highlights) {
      out.push(`- ${h.at.para}: ${h.quote}`);
      for (const n of h.notes) out.push(`    ${n.replace(/\s+/g, " ")}`);
    }
  }
  return { kind: "text", content: out.join("\n").replace(/\n+$/, "") + "\n" };
}
