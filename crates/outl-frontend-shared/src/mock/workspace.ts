import type { BlockNode, PageMeta, PageView, TodoState } from "../api/types";
import { READER_PAGES } from "./reader";
import { tokenize } from "./tokenize";

/**
 * An in-memory workspace for the browser mock. It is a fixture, not a
 * model of the CRDT: edits replace text in place and there is no op
 * log, no undo, no sync. Enough to render every screen with believable
 * content and to click around.
 */

export interface Seed {
  text: string;
  /** A fixed block id, so another seed can cite it as `((blk-<id>))`. */
  id?: string;
  children?: Seed[];
  /**
   * `key:: value` pairs, so the property line has something to draw.
   *
   * The mock exists so a client runs in a plain browser for
   * screenshots, which means a surface with no fixture data cannot be
   * looked at — and the property line is the surface that most needed
   * looking at. One seed carries an import stamp on purpose: it must
   * render *nothing*, so a regression that unhides it is visible here
   * rather than only in a unit test.
   */
  props?: Array<[string, string]>;
  /** The `blk-XXXXXX` handle other seeds can cite with `((…))` / `!((…))`. */
  handle?: string;
}

interface Page {
  meta: PageMeta;
  blocks: BlockNode[];
  /** Page-level `key:: value` pairs, what `PageView.page_properties` carries. */
  props: Array<[string, string]>;
}

/** What a page carries beyond its blocks: the `type::` and the property line. */
export interface PageExtras {
  page_type?: string;
  props?: Array<[string, string]>;
}

/** Seeds that carry a handle, so `resolve_embeds` can find their block. */
const handleOf = new Map<string, BlockNode>();

/** The block the incoming-reference count demo is about, and the handle seeds cite it by. */
export const REF_DEMO_ID = "mock-refdemo";
const REF_DEMO_HANDLE = `blk-${REF_DEMO_ID}`;

let nextId = 1;
const newId = () => `mock-${(nextId++).toString(36).padStart(6, "0")}`;

/** Fixture stand-in for the backend's `property_tokens`. */
function refValueTokens(props: Array<[string, string]> = []) {
  return Object.fromEntries(
    props.filter(([, v]) => v.includes("[[")).map(([, v]) => [v, tokenize(v)]),
  );
}

function block(seed: Seed): BlockNode {
  const m = /^(TODO|DOING|DONE) /.exec(seed.text);
  const todo = (m?.[1] as TodoState | undefined) ?? null;
  const text = m ? seed.text.slice(m[0].length) : seed.text;
  const node: BlockNode = {
    id: seed.id ?? newId(),
    text: seed.text,
    todo,
    tokens: tokenize(text),
    collapsed: false,
    properties: seed.props ?? [],
    ...(seed.props?.some(([, v]) => v.includes("[["))
      ? { property_tokens: refValueTokens(seed.props) }
      : {}),
    children: (seed.children ?? []).map(block),
  };
  if (seed.handle) handleOf.set(seed.handle, node);
  return node;
}

export function journalSlug(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

export function shiftDay(slug: string, by: number): string {
  const [y, m, d] = slug.split("-").map(Number);
  return journalSlug(new Date(y, m - 1, d + by));
}

export class MockWorkspace {
  readonly pages = new Map<string, Page>();

  constructor(today = new Date()) {
    const t = journalSlug(today);
    this.add("journal", t, [
      { text: "Planning the [[outl]] UI pass with a fresh look at #design", children: [
        { text: "Journal title reads as a day, not as an ISO date" },
        // Cited by two blocks and embedded by a third: the count reads 3.
        { id: REF_DEMO_ID, handle: REF_DEMO_HANDLE, text: "One popover surface everywhere" },
      ] },
      {
        text: "TODO Review the command palette sketch",
        props: [
          ["created", "2026-11-12T09:14:07.690+00:00"],
          ["priority", "high"],
          ["remind", "9am every 1h"],
          ["status", "waiting on Ana"],
        ],
      },
      { text: "DONE Ship the browser mock for screenshots" },
      { text: "Quoting ((blk-0utl01)) from the outl page" },
      { text: "!((blk-c1ient))" },
      { text: "A dangling ((blk-zzzzzz)) stays inert" },
      {
        text: "Call with [[Ana]] about **sync** on iOS",
        props: [
          ["owner", "[[Ana]]"],
          ["roam-uid", "callana-20261112-0611"],
        ],
      },
      { text: `Picked up from [[${shiftDay(t, -1)}]]` },
    ]);
    this.add("journal", shiftDay(t, -1), [
      { text: "Read about daily notes in [[outl]]" },
      { text: `Popovers: see ((${REF_DEMO_HANDLE}))` },
      { text: "TODO Write the RFC for the journal stream #design" },
    ]);
    this.add("journal", shiftDay(t, -3), [
      { text: "DOING Sketch the week strip for mobile" },
      { text: "Coffee with [[Ana]], talked about quick capture" },
    ]);
    this.add("journal", shiftDay(t, -4), [{ text: "Weekly review" }]);
    this.add("page", "outl", [
      { text: "Local-first outliner. Markdown on disk, CRDT underneath.", handle: "blk-0utl01" },
      { text: "Clients", handle: "blk-c1ient", children: [{ text: "TUI" }, { text: "Desktop" }, { text: "Mobile" }] },
      { text: `Menus follow the same rule ((${REF_DEMO_HANDLE}))` },
      { text: `!((${REF_DEMO_HANDLE}))` },
    ], true);
    this.add("page", "design", [{ text: "Notes on the visual system" }]);
    this.add("page", "ana", [{ text: "type:: person" }], false, "Ana");
    // The page the page-view demo plugin (`examples/page-view-demo`) draws.
    this.add("page", "demo-card", [{ text: "A card a plugin draws" }, { text: "Bump it from the view" }], false, "Demo card", {
      page_type: "demo-card",
      props: [
        ["type", "demo-card"],
        ["count", "3"],
      ],
    });
    // The pages `examples/reader` draws: a finished article and the queue.
    for (const r of READER_PAGES) this.add("page", r.slug, r.seeds, false, r.title, r.extras);
  }

  private add(
    kind: PageMeta["kind"],
    slug: string,
    seeds: Seed[],
    pinned = false,
    title = slug,
    extras: PageExtras = {},
  ) {
    this.pages.set(slug, {
      meta: {
        id: newId(),
        slug,
        title,
        kind,
        ...(pinned ? { pinned } : {}),
        ...(extras.page_type ? { page_type: extras.page_type } : {}),
      },
      blocks: seeds.map(block),
      props: extras.props ?? [],
    });
  }

  ensureJournal(slug: string): Page {
    if (!this.pages.has(slug)) this.add("journal", slug, [{ text: "" }]);
    return this.pages.get(slug)!;
  }

  bySlug(slug: string): Page | undefined {
    const key = slug.toLowerCase();
    return this.pages.get(key) ?? [...this.pages.values()].find((p) => p.meta.title.toLowerCase() === key);
  }

  /** A page by slug or id, the two spellings the rename and merge commands accept. */
  byRef(ref: string): Page | undefined {
    return this.byId(ref) ?? this.bySlug(ref);
  }

  /** Re-key a page under a new slug and title. The fixture has no links to rewrite. */
  rename(page: Page, slug: string, title: string) {
    this.pages.delete(page.meta.slug);
    page.meta = { ...page.meta, slug, title };
    this.pages.set(slug, page);
  }

  /** Append the source's blocks to the target and drop the source. */
  merge(source: Page, target: Page) {
    target.blocks.push(...source.blocks);
    this.pages.delete(source.meta.slug);
  }

  byId(pageId: string): Page | undefined {
    return [...this.pages.values()].find((p) => p.meta.id === pageId);
  }

  /** The block a `blk-…` handle names and the page that owns it. */
  resolveHandle(handle: string): [Page, BlockNode] | undefined {
    const node = handleOf.get(handle);
    if (!node) return undefined;
    for (const [page, n] of this.walk()) if (n === node) return [page, n];
    return undefined;
  }

  view(page: Page): PageView {
    return { page: page.meta, outline: page.blocks, backlinks: [], backlinks_order: "newest", page_properties: page.props,
      ...(page.props.some(([, v]) => v.includes("[["))
        ? { page_property_tokens: refValueTokens(page.props) }
        : {}) };
  }

  /** Every block, depth first, with the page that owns it. */
  *walk(): Generator<[Page, BlockNode, BlockNode[]]> {
    for (const page of this.pages.values()) {
      const go = function* (nodes: BlockNode[], path: BlockNode[]): Generator<[Page, BlockNode, BlockNode[]]> {
        for (const n of nodes) {
          yield [page, n, path];
          yield* go(n.children, [...path, n]);
        }
      };
      yield* go(page.blocks, []);
    }
  }

  /** The sibling list holding `id`, and its index there. */
  locate(page: Page, id: string): [BlockNode[], number] | undefined {
    const go = (nodes: BlockNode[]): [BlockNode[], number] | undefined => {
      const i = nodes.findIndex((n) => n.id === id);
      if (i >= 0) return [nodes, i];
      for (const n of nodes) {
        const hit = go(n.children);
        if (hit) return hit;
      }
      return undefined;
    };
    return go(page.blocks);
  }

  setText(node: BlockNode, text: string) {
    const fresh = block({ text });
    node.text = fresh.text;
    node.todo = fresh.todo;
    node.tokens = fresh.tokens;
  }

  insertAfter(page: Page, afterId: string | null, text = ""): BlockNode {
    const node = block({ text });
    const at = afterId ? this.locate(page, afterId) : undefined;
    if (at) at[0].splice(at[1] + 1, 0, node);
    else page.blocks.push(node);
    return node;
  }
}
