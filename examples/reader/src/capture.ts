/**
 * The read-later hook: a capture the host already fetched and cleaned becomes
 * one `type:: article` page. The cleaned text stays in the asset and is never
 * copied into blocks; the page body is a single `[title](url)` line.
 *
 * Delivery is at-least-once, so the hook dedupes on `capture-id`. It never
 * fetches anything: the host chose the URL and did the network work.
 */

import type { PluginContext, ReadLaterEvent } from "@outl/plugin-sdk";
import { listPages } from "./journal";
import { literal } from "./literal";
import { ARTICLE, K, hostOf, oneLine, prop, slugify } from "./props";

/** The optional word count kept at capture so the queue can show minutes. */
export const WORDS_KEY = "words";

const MAX_TITLE = 300;
const MAX_PERSON = 200;
const MAX_ERROR = 300;

function clip(s: string, max: number): string {
  return oneLine(s).slice(0, max).trim();
}

function text(v: unknown, max: number): string {
  return typeof v === "string" ? clip(v, max) : "";
}

/**
 * `<base>-<last six of the capture id>`: the id tail keeps two captures with
 * the same title (or of one site) on two pages instead of one overwriting the
 * other. The base falls back from the title to the host to `article`.
 */
export function articleSlug(
  ev: Pick<ReadLaterEvent, "url" | "title" | "captureId">,
): string {
  const base =
    slugify(text(ev.title, MAX_TITLE)) || slugify(hostOf(ev.url)) || "article";
  const tail = ev.captureId
    .slice(-6)
    .toLowerCase()
    .replace(/[^a-z0-9]/g, "");
  return `${base}-${tail || "x"}`;
}

/** The title shown for the capture: its own title, else the host, else the URL. */
export function articleTitle(
  ev: Pick<ReadLaterEvent, "url" | "title">,
): string {
  return text(ev.title, MAX_TITLE) || hostOf(ev.url) || clip(ev.url, MAX_TITLE);
}

/** The page properties of a capture, in the order they are written. Empty values are left out. */
export function articleProps(
  ev: ReadLaterEvent,
  saved: string,
): [string, string][] {
  const words =
    typeof ev.wordCount === "number" && Number.isFinite(ev.wordCount)
      ? Math.round(ev.wordCount)
      : 0;
  const all: [string, string][] = [
    [K.type, ARTICLE],
    [K.reading, "unread"],
    [K.title, articleTitle(ev)],
    [K.url, clip(ev.url, 2000)],
    [K.author, text(ev.byline, MAX_PERSON)],
    [K.site, text(ev.siteName, MAX_PERSON)],
    [K.saved, saved],
    [K.asset, text(ev.assetPath, 200)],
    [K.captureId, ev.captureId],
    [K.progress, "0"],
    [WORDS_KEY, words > 0 ? String(words) : ""],
    [K.error, text(ev.error, MAX_ERROR)],
  ];
  return all.filter(([, v]) => v !== "");
}

/**
 * `[label](url)` with the characters that would end the link early taken out
 * of both halves. Only an http(s) URL becomes a link; any other scheme writes
 * the label alone, neutralized so a `#` or `[[` in it stays text.
 */
export function bodyLink(label: string, url: string): string {
  const clean = label.replace(/[[\]]/g, "");
  // No `URL` in the plugin runtime: the scheme is read off the text.
  if (!/^https?:\/\/[^\s]/i.test(oneLine(url))) return literal(clean);
  const href = oneLine(url)
    .replace(/ /g, "%20")
    .replace(/\(/g, "%28")
    .replace(/\)/g, "%29");
  return `[${clean}](${href})`;
}

export function onReadLater(ctx: PluginContext, ev: ReadLaterEvent): void {
  // Without an id or a URL there is nothing to file: returning without a write
  // lets the host fall back to the plain journal line.
  if (
    typeof ev.captureId !== "string" ||
    ev.captureId === "" ||
    typeof ev.url !== "string" ||
    ev.url.trim() === ""
  ) {
    return;
  }
  if (listPages(ctx).some((p) => prop(p.props, K.captureId) === ev.captureId))
    return;

  const slug = articleSlug(ev);
  void ctx.page.create(slug);
  for (const [key, value] of articleProps(ev, ctx.page.today())) {
    void ctx.page.setProp(slug, key, value);
  }
  void ctx.page.appendTree(slug, [
    { text: bodyLink(articleTitle(ev), ev.url) },
  ]);
}
