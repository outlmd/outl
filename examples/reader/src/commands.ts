/**
 * Command handlers. Each one serves the palette (`args` is `undefined`) and the
 * views' bridge (`args` is whatever the frame posted, so it is input like any
 * other): nothing is trusted, and a refusal notifies and writes nothing.
 *
 * The validators are small pure functions so they test without a context.
 */

import type { Block, Page, PluginContext } from "@outl/plugin-sdk";
import {
  MAX_HIGHLIGHTS,
  isPlainObject,
  parseBlockId,
  parseLine,
  parseProgress,
  parseSlug,
  shouldWriteProgress,
  type Args,
} from "./args";
import { parseAt, formatAt } from "./at";
import { highlightsOf, listPages, logDone, pageBlocks } from "./journal";
import { literal } from "./literal";
import { normalizePrefs, readPrefs, writePrefs } from "./prefs";
import {
  K,
  QUEUE_SLUG,
  QUEUE_TYPE,
  isArticle,
  isReadingState,
  progressOf,
  prop,
  stateOf,
  titleOf,
  typeOf,
} from "./props";
import { writeTab } from "./queue";

function notify(ctx: PluginContext, msg: string): void {
  ctx.ui.notify(msg);
}

/**
 * The article a command acts on. The palette (`undefined`) means the only
 * article being read; a bridge call names the page, and it must be an article.
 */
function resolveArticle(ctx: PluginContext, args: Args): Page | null {
  const pages = listPages(ctx);
  if (args === undefined) {
    const reading = pages.filter(
      (p) => isArticle(p) && stateOf(p.props) === "reading",
    );
    if (reading.length === 1) return reading[0] ?? null;
    notify(
      ctx,
      reading.length === 0
        ? "No article is being read. Start one from the reading queue, then run this again."
        : "More than one article is being read. Use the buttons in the reader to pick which one.",
    );
    return null;
  }
  const slug = isPlainObject(args) ? parseSlug(args.page) : null;
  const page = slug === null ? undefined : pages.find((p) => p.slug === slug);
  if (page === undefined || !isArticle(page)) {
    notify(ctx, "That page is not a saved article, so Reader left it alone.");
    return null;
  }
  return page;
}

/** Highlight, note and remove only make sense from the reader, where the selection lives. */
function fromReader(ctx: PluginContext, args: Args): Page | null {
  if (args === undefined) {
    notify(
      ctx,
      "Select a passage in the reader to highlight it, then add a note or remove it there.",
    );
    return null;
  }
  return resolveArticle(ctx, args);
}

/** The highlight block `id` on `slug`, or null when it is not a highlight that lives there. */
export function findHighlight(
  ctx: PluginContext,
  slug: string,
  id: unknown,
): Block | null {
  const key = parseBlockId(id);
  if (key === null) return null;
  return (
    highlightsOf(pageBlocks(ctx, slug)).find(
      (b) => b.id === key && b.page === slug,
    ) ?? null
  );
}

/** Remember the tab the queue was on, so the next render opens the same one. */
function rememberTab(ctx: PluginContext, args: Args): void {
  if (isPlainObject(args) && isReadingState(args.tab)) writeTab(ctx, args.tab);
}

function markDone(ctx: PluginContext, page: Page): void {
  if (stateOf(page.props) === "done") {
    notify(ctx, `${titleOf(page)} is already done.`);
    return;
  }
  void ctx.page.setProp(page.slug, K.reading, "done");
  logDone(ctx, page.slug);
}

export function setReading(ctx: PluginContext, args: Args): void {
  const page = resolveArticle(ctx, args);
  if (page === null) return;
  const state = isPlainObject(args) ? args.state : undefined;
  if (!isReadingState(state)) {
    notify(ctx, "Say which state to set: unread, reading or done.");
    return;
  }
  rememberTab(ctx, args);
  if (state === "done") return markDone(ctx, page);
  if (stateOf(page.props) !== state)
    void ctx.page.setProp(page.slug, K.reading, state);
}

export function progress(ctx: PluginContext, args: Args): void {
  const page = resolveArticle(ctx, args);
  if (page === null) return;
  const value = parseProgress(isPlainObject(args) ? args.value : undefined);
  if (value === null) {
    notify(
      ctx,
      "Progress is recorded by the reader as you scroll; there is nothing to set from here.",
    );
    return;
  }
  const final = isPlainObject(args) && args.final === true;
  if (!shouldWriteProgress(progressOf(page.props), value, final)) return;
  void ctx.page.setProp(page.slug, K.progress, String(value));
  // Scrolling an unread article is reading it.
  if (stateOf(page.props) === "unread" && value > 0)
    void ctx.page.setProp(page.slug, K.reading, "reading");
}

export function done(ctx: PluginContext, args: Args): void {
  const page = resolveArticle(ctx, args);
  if (page === null) return;
  rememberTab(ctx, args);
  markDone(ctx, page);
}

export function highlight(ctx: PluginContext, args: Args): void {
  const page = fromReader(ctx, args);
  if (page === null || !isPlainObject(args)) return;
  const quote = parseLine(args.quote);
  const at = parseAt(typeof args.at === "string" ? args.at : undefined);
  if (quote === null || at === null) {
    notify(
      ctx,
      "That selection could not be saved as a highlight. Try selecting the passage again.",
    );
    return;
  }
  const where = formatAt(at);
  // The quote is the article's text: its markup is written as code spans.
  // `at` stays as the frame measured it, on the original text.
  const line = `> ${literal(quote)}`;
  const existing = highlightsOf(pageBlocks(ctx, page.slug));
  if (
    existing.some(
      (b) => prop(b.props, K.at) === where && b.text === line,
    )
  )
    return;
  if (existing.length >= MAX_HIGHLIGHTS) {
    notify(
      ctx,
      "This article already holds as many highlights as Reader keeps. Remove one to add another.",
    );
    return;
  }
  void ctx.page.appendTree(page.slug, [
    { text: line, props: { [K.at]: where } },
  ]);
}

export function note(ctx: PluginContext, args: Args): void {
  const page = fromReader(ctx, args);
  if (page === null || !isPlainObject(args)) return;
  const target = findHighlight(ctx, page.slug, args.highlight);
  const text = parseLine(args.text);
  if (target === null || text === null) {
    notify(
      ctx,
      "That note could not be added. Pick the highlight again and write a short line.",
    );
    return;
  }
  if (
    pageBlocks(ctx, page.slug).some(
      (b) => b.parent === target.id && b.text === text,
    )
  )
    return;
  void ctx.blocks.appendTree(target.id, [{ text }]);
}

export function removeHighlight(ctx: PluginContext, args: Args): void {
  const page = fromReader(ctx, args);
  if (page === null || !isPlainObject(args)) return;
  const target = findHighlight(ctx, page.slug, args.highlight);
  if (target === null) {
    notify(
      ctx,
      "That highlight is no longer on the page, so nothing was removed.",
    );
    return;
  }
  void ctx.blocks.delete(target.id);
}

export function prefs(ctx: PluginContext, args: Args): void {
  const current = readPrefs(ctx);
  if (!isPlainObject(args)) {
    notify(
      ctx,
      `Reader uses the ${current.theme} theme, ${current.size}px text and a ${current.width}ch column. Change them from the reader's settings.`,
    );
    return;
  }
  const next = normalizePrefs(args, current);
  if (
    next.theme !== current.theme ||
    next.size !== current.size ||
    next.width !== current.width
  ) {
    writePrefs(ctx, next);
  }
}

/** Create the queue page once. A page of that name that is something else is left alone. */
export function queue(ctx: PluginContext): void {
  const existing = listPages(ctx).find((p) => p.slug === QUEUE_SLUG);
  const hint = "Open the page reading-queue from the sidebar or search.";
  if (existing !== undefined && typeOf(existing.props) === QUEUE_TYPE) {
    notify(ctx, hint);
    return;
  }
  if (existing !== undefined && typeOf(existing.props) !== "") {
    notify(
      ctx,
      "A page named reading-queue already exists and is not a queue, so Reader left it as it is.",
    );
    return;
  }
  void ctx.page.create(QUEUE_SLUG);
  void ctx.page.setProp(QUEUE_SLUG, K.type, QUEUE_TYPE);
  notify(ctx, `The reading queue is ready. ${hint}`);
}

export function readLater(ctx: PluginContext): void {
  notify(
    ctx,
    "Reader never fetches pages itself. Save one with `outl capture --read <url>`, or use the share sheet on your phone.",
  );
}

const HANDLERS: Record<string, (ctx: PluginContext, args: Args) => void> = {
  queue,
  "read-later": readLater,
  "set-reading": setReading,
  progress,
  done,
  highlight,
  note,
  "remove-highlight": removeHighlight,
  prefs,
};

export function registerCommands(ctx: PluginContext): void {
  for (const [id, fn] of Object.entries(HANDLERS)) {
    ctx.commands.register(id, (args) => fn(ctx, args));
  }
}
