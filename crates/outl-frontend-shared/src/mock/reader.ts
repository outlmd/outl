import type { PluginPageViewDto } from "../api/plugins";
import type { PageExtras, Seed } from "./workspace";
import views from "./reader-views.json";

/**
 * The pages `examples/reader` draws, for the browser mock.
 *
 * Seeds mirror `examples/reader/demo-workspace` (same slugs, same property
 * header, the finished article with two highlights and a note), and the views
 * are served from `reader-views.json`, which `examples/reader/scripts/gen-mock.ts`
 * generates from the plugin's own code. Never edit the JSON by hand: a drift
 * test in the example fails when the plugin's output moves and the file does not.
 * The mock has no plugin host, so a command on these pages answers with the
 * same static view.
 */

export const READER_PLUGIN_ID = "app.outl.examples.reader";
const ARTICLE_TYPE = "article";
const QUEUE_TYPE = "reading-queue";

/** `contributes.commands` of the example's `plugin.json`: what the frame may ask the host to run. */
const READER_COMMANDS = [
  "queue",
  "read-later",
  "set-reading",
  "progress",
  "done",
  "highlight",
  "note",
  "remove-highlight",
  "prefs",
];

const ASSET = "assets/32674ad67b9e7dab96cbbd1ebe85fd8a74f536e41787e5ed3909ffa526e0b64e.md";

interface ReaderPage {
  slug: string;
  title: string;
  seeds: Seed[];
  extras: PageExtras;
}

/** The finished article and the queue page, as `MockWorkspace` adds them. */
export const READER_PAGES: ReaderPage[] = [
  {
    slug: views.article.slug,
    title: "What a Good Index Card Remembers",
    seeds: [
      {
        text: "> A card is small on purpose. It holds one claim, one reason and one place to find more, and when a thought refuses to fit, that refusal is the first useful thing the card tells you.",
        props: [["at", "3"]],
      },
      {
        text: "> the cards that survive are the ones that argue",
        props: [["at", "7:12-58"]],
        children: [{ text: "A good test for my own notes: would this one still be pulled out of the drawer a year from now?" }],
      },
    ],
    extras: {
      page_type: ARTICLE_TYPE,
      props: [
        ["type", ARTICLE_TYPE],
        ["reading", "done"],
        ["url", "https://example.com/margin-review/what-a-good-index-card-remembers"],
        ["title", "What a Good Index Card Remembers"],
        ["author", "Noor Halvorsen"],
        ["site", "Margin Review"],
        ["saved", "2026-12-08"],
        ["asset", ASSET],
        ["progress", "100"],
      ],
    },
  },
  {
    slug: views.queue.slug,
    title: "Reading queue",
    seeds: [{ text: "Open this page in the reader to see the queue, grouped by reading state." }],
    extras: {
      page_type: QUEUE_TYPE,
      props: [
        ["title", "Reading queue"],
        ["type", QUEUE_TYPE],
      ],
    },
  },
];

/** The reader's view of `slug`, or `null` for any page it does not draw. */
export function readerView(slug: unknown): PluginPageViewDto | null {
  const s = String(slug);
  const kind = s === views.article.slug ? "article" : s === views.queue.slug ? "queue" : null;
  if (!kind) return null;
  return {
    plugin_id: READER_PLUGIN_ID,
    page_type: kind === "article" ? ARTICLE_TYPE : QUEUE_TYPE,
    kind: "rich",
    html: views[kind].html,
    commands: READER_COMMANDS,
  };
}

/** What a command on a reader page answers: nothing ran, and the view is the one it already had. */
export function readerCommandReply(slug: unknown) {
  const view = readerView(slug);
  return view && { run: { applied: 0, notifications: [], errors: [], views: [] }, view };
}
