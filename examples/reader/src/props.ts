/**
 * The article data model: property keys, reading states and the small text
 * helpers every module shares. Keys are lowercase kebab-case so they pass the
 * 1.1 key charset; `reading` is deliberately not `status`, which users already
 * use for their own purposes.
 */

import type { Page, Props } from "@outl/plugin-sdk";
import { parseAt } from "./at";

export const ARTICLE = "article";
export const QUEUE_TYPE = "reading-queue";
export const QUEUE_SLUG = "reading-queue";

export const K = {
  type: "type",
  reading: "reading",
  url: "url",
  title: "title",
  author: "author",
  site: "site",
  saved: "saved",
  asset: "asset",
  captureId: "capture-id",
  progress: "progress",
  error: "error",
  at: "at",
} as const;

export const STATES = ["unread", "reading", "done"] as const;
export type ReadingState = (typeof STATES)[number];

export function isReadingState(v: unknown): v is ReadingState {
  return typeof v === "string" && (STATES as readonly string[]).includes(v);
}

/** Read one property, matching the key without regard to case. */
export function prop(props: Props | undefined, key: string): string | undefined {
  if (!props) return undefined;
  const wanted = key.toLowerCase();
  for (const k of Object.keys(props)) {
    if (k.toLowerCase() === wanted) return props[k];
  }
  return undefined;
}

export function typeOf(props: Props | undefined): string {
  return (prop(props, K.type) ?? "").trim().toLowerCase();
}

export function isArticle(p: { props?: Props }): boolean {
  return typeOf(p.props) === ARTICLE;
}

export function isQueue(p: { props?: Props }): boolean {
  return typeOf(p.props) === QUEUE_TYPE;
}

/** The `reading::` state, `unread` when missing or not one of the three. */
export function stateOf(props: Props | undefined): ReadingState {
  const v = (prop(props, K.reading) ?? "").trim().toLowerCase();
  return isReadingState(v) ? v : "unread";
}

/** `progress::` as an integer 0 to 100, 0 when missing or not a number. */
export function progressOf(props: Props | undefined): number {
  const n = Number.parseInt(prop(props, K.progress) ?? "", 10);
  return Number.isFinite(n) ? Math.min(100, Math.max(0, n)) : 0;
}

/** A property value is one line: a newline would start a second `.md` line. */
export function oneLine(s: string): string {
  return s.replace(/\s+/g, " ").trim();
}

/** A page slug is lowercase kebab-case, so non-ASCII titles fall back. */
export function slugify(s: string): string {
  return s
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40)
    .replace(/-+$/g, "");
}

export function hostOf(url: string): string {
  return /^https?:\/\/([^/?#:]+)/i.exec(url)?.[1] ?? "";
}

export function escapeHtml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/** The page's own title: `title::` when set, else the page title. */
export function titleOf(p: Pick<Page, "title" | "props">): string {
  return oneLine(prop(p.props, K.title) ?? "") || p.title;
}

/** Reading speed used for every "minutes" figure. */
export const WORDS_PER_MINUTE = 230;

export function minutesFor(words: number): number {
  return Math.max(1, Math.round(words / WORDS_PER_MINUTE));
}

/** A highlight is a block whose text is a Markdown quote and that carries a valid `at::`. */
export function isHighlight(b: { text: string; props?: Props }): boolean {
  return b.text.startsWith("> ") && parseAt(prop(b.props, K.at)) !== null;
}

/** The quoted text of a highlight block, without the `> ` marker. */
export function quoteOf(b: { text: string }): string {
  return b.text.replace(/^>\s?/, "").trim();
}
