/**
 * Paint the find bar's hits on the outline, with the CSS Custom
 * Highlight API: `Range`s registered under two names that `styles.css`
 * colours (`::highlight(outl-find)` / `::highlight(outl-find-current)`).
 *
 * Nothing in a row's DOM is touched. Wrapping hits in `<mark>` would
 * split the text nodes `<MarkdownInline />` holds, and the next reactive
 * update would land on a detached node.
 *
 * The count is on raw text and the paint is on rendered text, the TUI's
 * split (`outl-tui/src/view/find_highlight.rs`): a row is painted only
 * when its **raw** text counts, by re-matching what it shows. So a
 * resolved `((ref))` whose source matches is not painted on a row that
 * does not count, and a hit inside a hidden `**` marker paints the word
 * the reader sees.
 *
 * Where the API is missing (an old WebKit), nothing is painted; the
 * counter, the stepping and the selected row still say where a hit is.
 *
 * Cost (invariant 15): one `querySelectorAll` per match, never one
 * document scan per hit row, and a step repaints only the current hit.
 */
import { findInText, segmentsToRanges, type FindHit } from "@outl/shared/find";

/** The slice of `CSS.highlights` this module uses. */
export interface HighlightEnv {
  set(name: string, ranges: Range[]): void;
  clear(name: string): void;
}

export const FIND_ALL = "outl-find";
export const FIND_CURRENT = "outl-find-current";

/** The real registry, or `null` where the webview has none. */
export function browserHighlights(): HighlightEnv | null {
  const Ctor = (globalThis as { Highlight?: new (...r: Range[]) => unknown }).Highlight;
  const registry = (globalThis.CSS as { highlights?: Map<string, unknown> } | undefined)
    ?.highlights;
  if (typeof Ctor !== "function" || !registry) return null;
  return {
    set: (name, ranges) => {
      registry.set(name, new Ctor(...ranges));
    },
    clear: (name) => {
      registry.delete(name);
    },
  };
}

/**
 * The rendered prose of every mounted outline row, by block id: one
 * document scan. A body whose nearest row is another block is skipped,
 * which is a backlink row rendering the same block (its own
 * `data-backlink-row`, inside no outline row or inside another one).
 */
function rowBodies(root: ParentNode): Map<string, Element> {
  const out = new Map<string, Element>();
  for (const el of root.querySelectorAll("[data-find-body]")) {
    const id = el.getAttribute("data-find-body");
    if (id && el.closest("[data-block-id]")?.getAttribute("data-block-id") === id) out.set(id, el);
  }
  return out;
}

function textNodes(el: Element): Text[] {
  const out: Text[] = [];
  const walker = el.ownerDocument.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) out.push(n as Text);
  return out;
}

/** Every visible hit of `query` in one row, as DOM ranges. */
function rowRanges(el: Element, query: string): Range[] {
  const nodes = textNodes(el);
  const texts = nodes.map((n) => n.data);
  return segmentsToRanges(texts, findInText(texts.join(""), query)).map((s) => {
    const r = el.ownerDocument.createRange();
    r.setStart(nodes[s.startNode], s.startOffset);
    r.setEnd(nodes[s.endNode], s.endOffset);
    return r;
  });
}

/** What {@link paintHits} painted: each painted row's ranges, in order,
 *  so {@link paintCurrent} picks one without touching the DOM. */
export interface FindPaint {
  rows: Map<string, Range[]>;
  painted: number;
}

export const NO_PAINT: FindPaint = { rows: new Map(), painted: 0 };

/**
 * Paint every hit. Cost: one scan for the row bodies, then the rendered
 * text of the rows that count and are mounted (a folded row is not).
 */
export function paintHits(
  hits: readonly FindHit[],
  query: string,
  env: HighlightEnv | null,
  root: ParentNode = document,
): FindPaint {
  if (!env) return NO_PAINT;
  const bodies = hits.some((h) => !h.hidden) ? rowBodies(root) : new Map<string, Element>();
  const rows = new Map<string, Range[]>();
  const all: Range[] = [];
  for (const h of hits) {
    if (h.hidden || rows.has(h.blockId)) continue;
    const el = bodies.get(h.blockId);
    if (!el) continue;
    const ranges = rowRanges(el, query);
    rows.set(h.blockId, ranges);
    all.push(...ranges);
  }
  env.set(FIND_ALL, all);
  return { rows, painted: all.length };
}

/**
 * Mark `current` as the hit being previewed. It is the k-th raw hit in
 * its block, so it paints the k-th rendered one there (the last, when
 * the row shows fewer). Touches no DOM, so a step costs nothing per row.
 */
export function paintCurrent(
  paint: FindPaint,
  hits: readonly FindHit[],
  current: FindHit | null,
  env: HighlightEnv | null,
): boolean {
  if (!env) return false;
  const ranges = current ? paint.rows.get(current.blockId) : undefined;
  if (!current || !ranges || ranges.length === 0) {
    env.clear(FIND_CURRENT);
    return false;
  }
  const k = hits.filter((o) => o.blockId === current.blockId && o.start < current.start).length;
  env.set(FIND_CURRENT, [ranges[Math.min(k, ranges.length - 1)]]);
  return true;
}

export function clearFindPaint(env: HighlightEnv | null): void {
  env?.clear(FIND_ALL);
  env?.clear(FIND_CURRENT);
}
