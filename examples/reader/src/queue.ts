/**
 * The reading queue: grouping and the `reading-queue` page view.
 * Everything is read from the page list, so the view needs no state of its
 * own; the only per-article read is the highlight count of a done item.
 */

import type {
  Page,
  PageViewPage,
  PageViewResult,
  PluginContext,
} from "@outl/plugin-sdk";
import { WORDS_KEY } from "./capture";
import { highlightsOf, listPages, pageBlocks } from "./journal";
import { readPrefs } from "./prefs";
import {
  K,
  isArticle,
  isReadingState,
  oneLine,
  progressOf,
  prop,
  stateOf,
  titleOf,
} from "./props";
import type { ReadingState } from "./props";
import { metaOf, richQueue } from "./queue-view";

export interface QueueItem {
  slug: string;
  title: string;
  site: string;
  state: ReadingState;
  /** 0 to 100. */
  progress: number;
  /** Journal slug of the capture day (`YYYY-MM-DD`), "" when missing. */
  saved: string;
  /** Word count kept at capture, 0 when unknown. */
  words: number;
  /** Known only for the done items the queue counted. */
  highlights?: number;
}

export type Groups = Record<ReadingState, QueueItem[]>;

/** How many done items get a highlight count: one snapshot read each, newest first. */
export const COUNTED_DONE = 50;

export function toItem(p: Pick<Page, "slug" | "title" | "props">): QueueItem {
  const words = Number.parseInt(prop(p.props, WORDS_KEY) ?? "", 10);
  return {
    slug: p.slug,
    title: titleOf(p),
    site: oneLine(prop(p.props, K.site) ?? ""),
    state: stateOf(p.props),
    progress: progressOf(p.props),
    saved: oneLine(prop(p.props, K.saved) ?? ""),
    words: Number.isFinite(words) && words > 0 ? words : 0,
  };
}

function newestFirst(a: QueueItem, b: QueueItem): number {
  return (
    b.saved.localeCompare(a.saved) ||
    a.title.localeCompare(b.title) ||
    a.slug.localeCompare(b.slug)
  );
}

/**
 * Unread, reading and done, each in a stable order: reading by progress (most
 * advanced first), the others by capture day (newest first) then title.
 */
export function groupQueue(items: readonly QueueItem[]): Groups {
  const g: Groups = { unread: [], reading: [], done: [] };
  for (const it of items) g[it.state].push(it);
  g.reading.sort((a, b) => b.progress - a.progress || newestFirst(a, b));
  g.unread.sort(newestFirst);
  g.done.sort(newestFirst);
  return g;
}

/** Every article of the workspace; done items carry their highlight count when `counts` is on. */
export function queueItems(ctx: PluginContext, counts = true): QueueItem[] {
  const items = listPages(ctx).filter(isArticle).map(toItem);
  if (counts) {
    for (const it of groupQueue(items).done.slice(0, COUNTED_DONE)) {
      it.highlights = highlightsOf(pageBlocks(ctx, it.slug)).length;
    }
  }
  return items;
}

const TEXT_ORDER: readonly ReadingState[] = ["reading", "unread", "done"];
const HEADING: Record<ReadingState, string> = {
  unread: "Unread",
  reading: "Reading",
  done: "Done",
};

function itemLine(it: QueueItem): string {
  const meta = metaOf(it);
  return `- ${it.title} [[${it.slug}]]${meta ? ` · ${meta}` : ""}`;
}

/** The queue as text: a heading per state, or just the lines when `heading` is off. */
export function textQueue(
  groups: Groups,
  states: readonly ReadingState[] = TEXT_ORDER,
  heading = true,
): string {
  const out: string[] = [];
  for (const s of TEXT_ORDER.filter((x) => states.includes(x))) {
    const list = groups[s];
    if (heading) out.push(`${HEADING[s]} (${list.length})`);
    out.push(
      ...(list.length > 0
        ? list.map(itemLine)
        : heading
          ? ["(nothing here)"]
          : []),
    );
    if (heading) out.push("");
  }
  return out.join("\n").trim();
}

const TAB_KEY = "queue-tab";

/** The tab the user last used, kept on the device so a re-render shows the same one. */
export function readTab(
  ctx: Pick<PluginContext, "storage">,
): ReadingState | null {
  try {
    const v: unknown = ctx.storage.get(TAB_KEY);
    return isReadingState(v) ? v : null;
  } catch {
    return null;
  }
}

export function writeTab(
  ctx: Pick<PluginContext, "storage">,
  tab: ReadingState,
): void {
  if (readTab(ctx) !== tab) void ctx.storage.set(TAB_KEY, tab);
}

export function queueView(
  page: PageViewPage,
  ctx: PluginContext,
): PageViewResult {
  const groups = groupQueue(queueItems(ctx, true));
  if (page.form === "text") {
    return { kind: "text", content: `Reading queue\n\n${textQueue(groups)}` };
  }
  const stored = readTab(ctx);
  const tab = stored ?? (groups.reading.length > 0 ? "reading" : "unread");
  return { kind: "rich", html: richQueue(groups, readPrefs(ctx), tab) };
}
