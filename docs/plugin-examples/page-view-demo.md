# Page View Demo

> **Capabilities:** `page-view`, `capture:read-later` (+ `slash-command`) · [Source on GitHub](https://github.com/outlmd/outl/tree/main/examples/page-view-demo)

A page type with its own interactive view, a command that writes page properties, and a hook that files a link you saved to read later.
It targets plugin API 1.1 (`"api": "^1.1"`).

## What it demonstrates

**`page-view`.**
A page whose `type::` property is `demo-card` opens as the plugin's view instead of the outline.
`ctx.views.register("demo-card", fn)` returns `{ kind: "rich", html }` for the GUI clients, or `{ kind: "text", content }` when the page carries `view:: text`, which is the only form the TUI and `outl plugin view` draw.

**The bridge.**
The rich view's button runs `parent.postMessage({ type: "outl:command", command: "bump", args: { page } }, "*")`.
The host accepts the message only from that iframe, only for a command the manifest declares, and only with a JSON-object `args` under 16 KiB.
It then runs `bump`, applies the write and re-renders the view, so the new count shows without a reload.

**Properties.**
`bump` reads `count::` from the snapshot (`ctx.page.list()` returns each page's `props`) and writes the next value with `ctx.page.setProp`.
The same handler serves the palette, where `args` is `undefined`, and the button, where it names the page.
`args` is untrusted input, so the handler only touches a page that really is a demo card.

**`ctx.page.today()`.**
`log-today` appends a line to today's journal with `ctx.page.appendTree(ctx.page.today(), …)`.
The plugin never computes a date.

**`capture:read-later`.**
`ctx.capture.onReadLater` receives a saved link after the **host** fetched and cleaned it.
The hook creates a page with `url::`, `title::`, `asset::` (the article, stored under `assets/`) and `capture-id::`.
When the fetch failed (`error` is set) it still creates the page, with `url::` and `error::`.

**Dedupe.**
Delivery is at-least-once: if the host applies the writes and then fails to delete the capture file, the next drain delivers the same `captureId`.
The hook checks for a page that already carries that `capture-id::` and does nothing if there is one.

## The code

```ts
/**
 * Page View Demo — example outl plugin (API 1.1).
 *
 * Three pieces of the 1.1 surface in one small plugin:
 *
 * - **`ctx.views.register`** — a page whose `type::` is `demo-card` opens as
 *   this plugin's view instead of the outline. The view is an interactive
 *   (rich) document with a button, or plain text when the page carries
 *   `view:: text` (that is also all the TUI ever shows).
 * - **`ctx.page.setProp`** — the `bump` command increments the page's `count::`
 *   property. The button in the view reaches it through the bridge, so the
 *   same handler serves the palette (no args) and the view (`args`).
 * - **`ctx.capture.onReadLater`** — a captured link arrives already fetched and
 *   cleaned by the host; the hook files it as a `demo-card` page.
 *
 * Everything reads from the turn snapshot and writes through intents, so a
 * value written this turn shows up in the next one.
 */

import {
  definePlugin,
  type Block,
  type Page,
  type PageViewPage,
  type PageViewResult,
  type PluginContext,
  type ReadLaterEvent,
} from "@outl/plugin-sdk";

const PAGE_TYPE = "demo-card";

/** Read one property, matching the key without regard to case. */
function prop(props: Record<string, string> | undefined, key: string): string | undefined {
  if (!props) return undefined;
  const wanted = key.toLowerCase();
  for (const k of Object.keys(props)) {
    if (k.toLowerCase() === wanted) return props[k];
  }
  return undefined;
}

function isDemoCard(p: Page): boolean {
  return prop(p.props, "type")?.trim().toLowerCase() === PAGE_TYPE;
}

/** `count::` as a non-negative integer, 0 when missing or not a number. */
function countOf(props: Record<string, string> | undefined): number {
  const n = Number.parseInt(prop(props, "count") ?? "", 10);
  return Number.isFinite(n) && n > 0 ? n : 0;
}

function escapeHtml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** A property value is one line: a newline would start a second `.md` line. */
function oneLine(s: string): string {
  return s.replace(/\s+/g, " ").trim();
}

/** A page slug is lowercase kebab-case, so non-ASCII titles fall back. */
function slugify(s: string): string {
  return s
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40)
    .replace(/-+$/g, "");
}

function hostOf(url: string): string {
  return /^https?:\/\/([^/?#:]+)/i.exec(url)?.[1] ?? "";
}

/** Properties the view lists, in a stable order, without the ones it shows itself. */
function listedProps(page: PageViewPage): [string, string][] {
  return Object.entries(page.props ?? {})
    .filter(([k]) => !["type", "count", "view"].includes(k.toLowerCase()))
    .sort(([a], [b]) => a.localeCompare(b));
}

function textView(page: PageViewPage): PageViewResult {
  const lines = [`# ${page.title}`, "", `count: ${countOf(page.props)}`];
  for (const [k, v] of listedProps(page)) lines.push(`${k}: ${v}`);
  lines.push("", `${page.blocks.length} blocks`);
  return { kind: "text", content: lines.join("\n") };
}

function richView(page: PageViewPage): PageViewResult {
  const rows = listedProps(page)
    .map(([k, v]) => `<tr><th>${escapeHtml(k)}</th><td>${escapeHtml(v)}</td></tr>`)
    .join("");
  const withProps = page.blocks.filter((b: Block) => b.props !== undefined).length;
  // The button reaches the host through the bridge: the message names one of
  // the plugin's declared commands, and the host runs it, applies its writes
  // and re-renders this document. The page slug rides in `args`.
  const html = `<!doctype html>
<meta charset="utf-8">
<style>
  :root { color-scheme: light dark; font-family: system-ui, sans-serif; }
  body { margin: 1.5rem; }
  h1 { margin: 0 0 .5rem; font-size: 1.25rem; }
  .count { font-size: 2.5rem; margin: .5rem 0; }
  th { text-align: left; padding-right: 1rem; font-weight: 600; }
  button { font: inherit; padding: .4rem .9rem; }
  small { opacity: .7; }
</style>
<h1>${escapeHtml(page.title)}</h1>
<div class="count">${countOf(page.props)}</div>
<button id="bump" data-page="${escapeHtml(page.slug)}">Bump</button>
<table>${rows}</table>
<p><small>${page.blocks.length} blocks, ${withProps} with properties</small></p>
<script>
  document.getElementById("bump").addEventListener("click", function (e) {
    parent.postMessage(
      { type: "outl:command", command: "bump", args: { page: e.currentTarget.dataset.page } },
      "*"
    );
  });
</script>`;
  return { kind: "rich", html };
}

/** The page a read-later capture becomes: title, link and the cleaned article. */
function readLaterPage(ctx: PluginContext, ev: ReadLaterEvent): void {
  const label = oneLine(ev.title ?? "") || hostOf(ev.url) || ev.url;
  const base = slugify(ev.title ?? "") || slugify(hostOf(ev.url)) || "article";
  // The capture id is a ULID: its tail keeps two captures of one site apart.
  const slug = `${base}-${ev.captureId.slice(-6).toLowerCase()}`;

  ctx.page.create(slug);
  ctx.page.setProp(slug, "type", PAGE_TYPE);
  ctx.page.setProp(slug, "title", label);
  ctx.page.setProp(slug, "url", oneLine(ev.url));
  ctx.page.setProp(slug, "capture-id", ev.captureId);
  if (ev.assetPath) ctx.page.setProp(slug, "asset", ev.assetPath);
  if (ev.error) ctx.page.setProp(slug, "error", oneLine(ev.error));

  const body = [{ text: `[${label}](${ev.url})` }];
  if (ev.assetPath) body.push({ text: `[Saved article](${ev.assetPath})` });
  if (ev.excerpt) body.push({ text: oneLine(ev.excerpt) });
  ctx.page.appendTree(slug, body);
}

export default definePlugin({
  activate(ctx: PluginContext) {
    // Palette: no args, so it acts on the first demo-card page. View button:
    // `args.page` names the page the view belongs to.
    ctx.commands.register("bump", async (args) => {
      const cards = (await ctx.page.list()).filter(isDemoCard);
      // `args` comes from a document the plugin wrote, but a message is input
      // all the same: only a page that really is a demo card is touched.
      const wanted = typeof args?.page === "string" ? args.page : undefined;
      const target = wanted ? cards.find((p) => p.slug === wanted) : cards[0];
      if (!target) {
        ctx.ui.notify("No demo-card page. Give a page the property `type:: demo-card`.");
        return;
      }
      const next = countOf(target.props) + 1;
      ctx.page.setProp(target.slug, "count", String(next));
      ctx.ui.notify(`${target.title}: ${next}`);
    });

    // Appends a line to today's journal. `today()` is the same slug the
    // clients open for "today", so the plugin never computes a date itself.
    ctx.commands.register("log-today", async () => {
      const cards = (await ctx.page.list()).filter(isDemoCard);
      const total = cards.reduce((n, p) => n + countOf(p.props), 0);
      ctx.page.appendTree(ctx.page.today(), [
        { text: `Demo cards: ${cards.length}, bumped ${total} times` },
      ]);
    });

    ctx.views.register(PAGE_TYPE, (page) =>
      prop(page.props, "view")?.trim().toLowerCase() === "text" ? textView(page) : richView(page),
    );

    // At-least-once: if the host fails to delete the capture file after this
    // hook ran, the same event arrives again. The capture id is what makes the
    // replay a no-op.
    ctx.capture.onReadLater(async (ev) => {
      const seen = (await ctx.page.list()).some((p) => prop(p.props, "capture-id") === ev.captureId);
      if (seen) return;
      readLaterPage(ctx, ev);
    });
  },
});
```

## Manifest

- **`api`**: `^1.1`, because the plugin uses the 1.1 surface.
- **`capabilities`**: `["slash-command", "page-view", "capture:read-later"]`.
- **`permissions`**: `["read-page", "write-page", "submit-op"]`.
  Writing a property is a write, so it needs `write-page`.
  There is no `network:` permission, and `capture:read-later` grants none: the host fetches, not the plugin.
- **`contributes.commands`**: `bump` and `log-today`.
  `bump` has to be declared even though the button is what calls it, because the bridge only runs declared commands.
- **`contributes.pageViews`**: `[{ "pageType": "demo-card" }]`.

## Where it runs

`page-view` draws a sandboxed iframe on desktop and mobile, and the `text` kind in the TUI (`g w`) and from `outl plugin view`.
`capture:read-later` runs where the host fetches links: the desktop and mobile apps.
See [Plugins → Capabilities per client](../plugins.md#capabilities-per-client).

## Try it

```sh
outl -w <workspace> plugin install ./examples/page-view-demo --yes
outl -w <workspace> page create my-card --content '[{"text":"first block"}]'
outl -w <workspace> page prop set my-card type=demo-card
outl -w <workspace> plugin run app.outl.examples.page-view-demo bump
outl -w <workspace> page prop set my-card view=text
outl -w <workspace> plugin view app.outl.examples.page-view-demo my-card
```

```text
my-card: 1
Applied 1 change(s).
# my-card

count: 1

1 blocks
```

Open `my-card` in the desktop or mobile app to see the rich view and press **Bump**.
To see a read-later capture, run `outl -w <workspace> capture --read https://example.com/post` and open the app: the next drain files the page.

The API behind each piece is in [Plugin API](../plugin-api.md), and the reasoning is in [RFC 0723](../rfcs/0723-plugin-api-1-1.md).
