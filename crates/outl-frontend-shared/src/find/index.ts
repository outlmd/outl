/**
 * Find a literal query in block text: the **declared mirror** of
 * `outl_md::find` (`crates/outl-md/src/find.rs`), which owns the rule.
 *
 * It is a mirror and not a Tauri command because the webview has to
 * re-match the text it **rendered** (markers hidden, refs resolved) to
 * paint a hit, and only the webview has that text. Counting with Rust
 * and painting with TypeScript would be two matchers; this is one rule
 * in two languages, and both run
 * `crates/outl-md/tests/fixtures/find_cases.json`
 * (`find.parity.test.ts` here, `find::fixture` there). Change one side
 * and the other fails.
 *
 * The traps the fixture pins:
 *
 * - Offsets are **code points** (Rust `char`), never UTF-16 units.
 * - Smartcase reads the Unicode `Uppercase` property, which is Rust's
 *   `char::is_uppercase`, not `\p{Uppercase}` (they differ on `Ⓐ`).
 * - Case folds **per char**: `'İ'` lowercases to two chars, and
 *   lowercasing the whole string would shift every offset after it.
 */
import type { BlockNode } from "../api/types";
import { rawTextWithTodo } from "../outline";

/** A half-open `[start, end)` range of code points. */
export type CharRange = [number, number];

const UPPERCASE = /\p{Uppercase}/u;

/** A query resolved once: its chars, folded copies, and smartcase. */
interface Needle {
  chars: string[];
  lower: string[];
  ignoreCase: boolean;
}

function needle(query: string): Needle | null {
  if (query === "") return null;
  const chars = Array.from(query);
  return {
    chars,
    lower: chars.map((c) => c.toLowerCase()),
    ignoreCase: !chars.some((c) => UPPERCASE.test(c)),
  };
}

/** Every non-overlapping match in `hay` (one code point per entry). The
 *  fold is `outl_md::find::char_eq_ci` (equal, or equal lowercased),
 *  with each side lowercased once up front instead of once per compare.
 *  It is per char, so the folded copy's indices stay the hay's. */
function scan(n: Needle, hay: string[], emit: (start: number, end: number) => void): void {
  const len = n.chars.length;
  const lowerHay = n.ignoreCase ? hay.map((c) => c.toLowerCase()) : hay;
  let i = 0;
  while (i + len <= hay.length) {
    let hit = true;
    for (let j = 0; j < len; j++) {
      const h = hay[i + j];
      if (h === n.chars[j]) continue;
      if (n.ignoreCase && lowerHay[i + j] === n.lower[j]) continue;
      hit = false;
      break;
    }
    if (hit) {
      emit(i, i + len);
      i += len;
    } else {
      i += 1;
    }
  }
}

/** Every non-overlapping occurrence of `query` in `text`, left to right,
 *  as code point ranges. Mirror of `outl_md::find::find_in_text`. */
export function findInText(text: string, query: string): CharRange[] {
  const n = needle(query);
  if (!n) return [];
  const out: CharRange[] = [];
  scan(n, Array.from(text), (s, e) => out.push([s, e]));
  return out;
}

/** One occurrence of the query on the page. */
export interface FindHit {
  blockId: string;
  /** Preorder position within the searched roots, folded blocks
   *  included: `outl_md::find::FindMatch::flat_index`. */
  flat: number;
  start: number;
  end: number;
  /** A collapsed block above it hides the row. */
  hidden: boolean;
}

/** Every hit in `roots`, plus what a bar needs to land. */
export interface PageFind {
  hits: FindHit[];
  /** How many hits are hidden by a fold. */
  folded: number;
  /** Preorder position of `originId`, `null` when it is not in `roots`
   *  (nothing selected, or a selection outside the zoom). */
  originFlat: number | null;
}

export const EMPTY_FIND: PageFind = { hits: [], folded: 0, originFlat: null };

/**
 * Search the raw text of `roots` (TODO prefix included, so `todo`
 * matches it) in document order, children of folded blocks included.
 * Mirror of `outl_md::find::find_in_outline`, with the fold and the
 * origin read in the same walk so a keystroke costs one pass.
 */
export function findInBlocks(
  roots: readonly BlockNode[],
  query: string,
  originId: string | null = null,
): PageFind {
  const n = needle(query);
  const out: PageFind = { hits: [], folded: 0, originFlat: null };
  let flat = 0;
  const walk = (blocks: readonly BlockNode[], hidden: boolean): void => {
    for (const b of blocks) {
      const at = flat++;
      if (b.id === originId) out.originFlat = at;
      if (n) {
        scan(n, Array.from(rawTextWithTodo(b)), (start, end) => {
          out.hits.push({ blockId: b.id, flat: at, start, end, hidden });
          if (hidden) out.folded += 1;
        });
      }
      walk(b.children, hidden || b.collapsed);
    }
  };
  walk(roots, false);
  return out;
}

/** The first hit accepted by `ok` at or after `here` (`[flat, char]`),
 *  wrapping to the first accepted one. Mirror of
 *  `outl_md::find::first_match_from`. */
export function firstMatchFrom<T extends { flat: number; start: number }>(
  hits: readonly T[],
  here: [number, number],
  ok: (hit: T) => boolean,
): number | null {
  const atOrAfter = (h: T) =>
    h.flat > here[0] || (h.flat === here[0] && h.start >= here[1]);
  const i = hits.findIndex((h) => ok(h) && atOrAfter(h));
  if (i >= 0) return i;
  const j = hits.findIndex(ok);
  return j >= 0 ? j : null;
}

/** Where a bar lands: the first visible hit from the origin (`caret`
 *  inside block `originFlat`, the top when there is none), else the
 *  first hit at all from there (it is counted, and waits for `Enter`).
 *  Mirror of `outl_md::find::landing_index`. */
export function landingIndex(
  find: Pick<PageFind, "hits" | "originFlat">,
  caret: number,
): number | null {
  const here: [number, number] = find.originFlat === null ? [0, 0] : [find.originFlat, caret];
  return (
    firstMatchFrom(find.hits, here, (h) => !h.hidden) ?? firstMatchFrom(find.hits, here, () => true)
  );
}

/** `↓` / `↑`: the next or previous hit, wrapping. */
export function stepIndex(len: number, current: number | null, forward: boolean): number | null {
  if (len === 0) return null;
  if (current === null) return 0;
  return forward ? (current + 1) % len : (current + len - 1) % len;
}

/** A code point range resolved onto a list of text nodes, in UTF-16
 *  offsets: what a DOM `Range` takes. */
export interface NodeSpan {
  startNode: number;
  startOffset: number;
  endNode: number;
  endOffset: number;
}

/**
 * Resolve code point ranges over the concatenation of `texts` onto
 * `(node index, UTF-16 offset)` pairs. Pure, so a painter only has to
 * collect text nodes and build `Range`s from the answer.
 *
 * A start on a node boundary lands at the start of the next node and an
 * end at the end of the previous one, so a range never begins or ends
 * in a node it covers none of.
 *
 * Linear in the text plus the ranges when `ranges` is ordered, which
 * `findInText`'s answer is: each node's code point → UTF-16 table is
 * built once, and the node search resumes where the last range started.
 * One long node with thousands of one-letter hits must not cost a walk
 * from the node's start per endpoint.
 */
export function segmentsToRanges(texts: readonly string[], ranges: readonly CharRange[]): NodeSpan[] {
  // Code point start of each node, and each node's code point → UTF-16
  // offset table (one entry per code point, plus the end).
  const units: number[][] = [];
  const starts: number[] = [];
  let total = 0;
  for (const t of texts) {
    const table = [0];
    for (const c of t) table.push(table[table.length - 1] + c.length);
    starts.push(total);
    units.push(table);
    total += table.length - 1;
  }
  const locate = (cp: number, isEnd: boolean, from: number): number => {
    for (let k = from; k < units.length; k++) {
      const s = starts[k];
      const e = s + units[k].length - 1;
      if (isEnd ? cp > s && cp <= e : cp >= s && cp < e) return k;
    }
    return -1;
  };
  const out: NodeSpan[] = [];
  let hintNode = 0;
  let hintCp = 0;
  for (const [s, e] of ranges) {
    if (e <= s || e > total) continue;
    const a = locate(s, false, s >= hintCp ? hintNode : 0);
    if (a < 0) continue;
    hintNode = a;
    hintCp = s;
    // `e > s` puts the end in the start's node or a later one.
    const b = locate(e, true, a);
    if (b < 0) continue;
    out.push({
      startNode: a,
      startOffset: units[a][s - starts[a]],
      endNode: b,
      endOffset: units[b][e - starts[b]],
    });
  }
  return out;
}
