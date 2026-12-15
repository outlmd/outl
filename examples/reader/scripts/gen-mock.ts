/**
 * Regenerates `crates/outl-frontend-shared/src/mock/reader-views.json`: the
 * article and queue views the plugin draws for the demo workspace, so the
 * `?mock=1` browser mode and the screenshots show what the plugin really
 * renders instead of a hand-kept copy of its markup.
 *
 *   bun run gen-mock            (inside examples/reader)
 *
 * `test/mock-fixture.test.ts` fails when the committed file is stale.
 * Nothing here depends on the clock, so two runs write the same bytes.
 */

import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import type { Block, Page, PageViewPage, PluginContext, Props } from "@outl/plugin-sdk";
import { articleView } from "../src/article-view";
import { queueView } from "../src/queue";
import { fakeCtx } from "../test/fake-ctx";

const here = dirname(fileURLToPath(import.meta.url));
const demo = resolve(here, "../demo-workspace");

export const MOCK_JSON = resolve(here, "../../../crates/outl-frontend-shared/src/mock/reader-views.json");
/** The finished article of the demo workspace: two highlights and a note. */
export const ARTICLE_SLUG = "what-a-good-index-card-remembers";
export const QUEUE_SLUG = "reading-queue";

interface Parsed {
  props: Props;
  blocks: Block[];
}

/** `key:: value` header, a blank line, then `- ` bullets (two spaces per level, `key:: value` lines under a bullet). */
function parsePage(slug: string, md: string): Parsed {
  const props: Props = {};
  const blocks: Block[] = [];
  const stack: Block[] = [];
  let inHeader = true;
  for (const line of md.split("\n")) {
    const prop = /^\s*([a-z][a-z0-9-]*):: (.*)$/.exec(line);
    if (inHeader && prop) {
      props[prop[1]] = prop[2];
      continue;
    }
    const bullet = /^( *)- (.*)$/.exec(line);
    if (bullet) {
      inHeader = false;
      const depth = bullet[1].length / 2;
      stack.length = depth;
      const b: Block = {
        id: `${slug}:${blocks.length + 1}`,
        text: bullet[2],
        parent: depth === 0 ? null : stack[depth - 1].id,
        page: slug,
        todo: null,
      };
      blocks.push(b);
      stack[depth] = b;
    } else if (prop && blocks.length > 0) {
      const last = blocks[blocks.length - 1];
      last.props = { ...last.props, [prop[1]]: prop[2] };
    }
  }
  return { props, blocks };
}

function loadDemo(): Map<string, Parsed> {
  const pages = new Map<string, Parsed>();
  const dir = join(demo, "pages");
  for (const f of readdirSync(dir).filter((n) => n.endsWith(".md")).sort()) {
    const slug = f.slice(0, -3);
    pages.set(slug, parsePage(slug, readFileSync(join(dir, f), "utf8")));
  }
  return pages;
}

/** A plain `Page`, the way `ctx.page.list()` hands it out. */
function pageOf(slug: string, p: Parsed): Page {
  return { slug, title: p.props.title ?? slug, kind: "page", props: p.props };
}

export interface MockViews {
  article: { slug: string; html: string };
  queue: { slug: string; html: string };
}

function richHtml(name: string, r: ReturnType<typeof articleView>): string {
  if (r === null || r.kind !== "rich") throw new Error(`${name}: expected a rich view`);
  return r.html;
}

export function buildMock(): MockViews {
  const pages = loadDemo();
  const f = fakeCtx({
    pages: [...pages].map(([slug, p]) => pageOf(slug, p)),
    blocks: [...pages.values()].flatMap((p) => p.blocks),
  });
  const ctx = {
    ...f.ctx,
    assets: {
      readText: (path: string): string | null => {
        // The demo's own files only: a path that leaves `assets/` reads nothing.
        if (!/^assets\/[0-9a-f]{64}\.md$/.test(path)) return null;
        return readFileSync(join(demo, path), "utf8");
      },
    },
  } as unknown as PluginContext;

  const view = (slug: string): PageViewPage => {
    const p = pages.get(slug);
    if (!p) throw new Error(`demo workspace has no page ${slug}`);
    return { ...pageOf(slug, p), blocks: p.blocks, form: "rich" };
  };
  return {
    article: { slug: ARTICLE_SLUG, html: richHtml("article", articleView(view(ARTICLE_SLUG), ctx)) },
    queue: { slug: QUEUE_SLUG, html: richHtml("queue", queueView(view(QUEUE_SLUG), ctx)) },
  };
}

export function renderJson(v: MockViews): string {
  return `${JSON.stringify(v, null, 2)}\n`;
}

if (import.meta.main) {
  writeFileSync(MOCK_JSON, renderJson(buildMock()));
  console.log(`wrote ${MOCK_JSON}`);
}
