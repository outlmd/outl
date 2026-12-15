/**
 * Paint highlights over a paragraph without breaking its markup.
 *
 * A paragraph's inline content is a list of text segments, each with the
 * wrappers around it (`em`, `strong`, ...). Offsets count UTF-16 code units
 * of the segments' text joined together, which is exactly the paragraph's
 * `textContent`, so an `at::` range maps onto the segments directly. A
 * `<mark>` is placed per piece, inside the wrappers of the segment it sits
 * in, so a highlight that crosses `**bold**` becomes three marks and the tags
 * stay balanced.
 *
 * Overlap rule: where two highlights cover the same characters, the one that
 * comes first in the `marks` array owns them. The caller sorts by page order,
 * so the older highlight wins and the result is the same on every device.
 */

import { escapeHtml } from "./props";

export type Tag = "em" | "strong" | "del" | "code" | "link" | "img";

/** A run of text and the wrappers around it, outermost first. */
export interface Seg {
  text: string;
  tags: readonly Tag[];
}

/** A highlight to paint: its block id and, when partial, the character range. */
export interface Mark {
  id: string;
  start?: number;
  end?: number;
}

interface Span {
  a: number;
  b: number;
  id: string | null;
}

const OPEN: Record<Tag, string> = {
  em: "<em>",
  strong: "<strong>",
  del: "<del>",
  code: "<code>",
  link: '<span class="link">',
  img: '<span class="img">',
};
const CLOSE: Record<Tag, string> = {
  em: "</em>",
  strong: "</strong>",
  del: "</del>",
  code: "</code>",
  link: "</span>",
  img: "</span>",
};

/** The text a list of segments renders to: the paragraph's `textContent`. */
export function segsText(segs: readonly Seg[]): string {
  let s = "";
  for (const g of segs) s += g.text;
  return s;
}

function clampInt(
  v: number | undefined,
  fallback: number,
  max: number,
): number {
  const n =
    typeof v === "number" && Number.isFinite(v) ? Math.trunc(v) : fallback;
  return Math.min(max, Math.max(0, n));
}

/** Split `[0, total)` at every mark boundary and name the owner of each piece. */
function spansFor(marks: readonly Mark[], total: number): Span[] {
  const ranges: { id: string; s: number; e: number }[] = [];
  for (const m of marks) {
    const s = clampInt(m.start, 0, total);
    const e = clampInt(m.end, total, total);
    if (s < e) ranges.push({ id: m.id, s, e });
  }
  const cuts = new Set<number>([0, total]);
  for (const r of ranges) {
    cuts.add(r.s);
    cuts.add(r.e);
  }
  const points = [...cuts].sort((x, y) => x - y);
  const spans: Span[] = [];
  for (let i = 0; i + 1 < points.length; i++) {
    const a = points[i];
    const b = points[i + 1];
    const owner = ranges.find((r) => r.s <= a && r.e >= b);
    const id = owner ? owner.id : null;
    const prev = spans[spans.length - 1];
    if (prev && prev.id === id) prev.b = b;
    else spans.push({ a, b, id });
  }
  return spans;
}

function wrap(tags: readonly Tag[], inner: string): string {
  let html = inner;
  for (let i = tags.length - 1; i >= 0; i--)
    html = OPEN[tags[i]] + html + CLOSE[tags[i]];
  return html;
}

/** The inline HTML of a paragraph with its highlights painted in. Never throws. */
export function paintSegments(
  segs: readonly Seg[],
  marks: readonly Mark[] = [],
): string {
  const total = segsText(segs).length;
  const spans = marks.length > 0 ? spansFor(marks, total) : [];
  let html = "";
  let offset = 0;
  let si = 0;
  for (const seg of segs) {
    const end = offset + seg.text.length;
    if (seg.text === "") continue;
    if (spans.length === 0) {
      html += wrap(seg.tags, escapeHtml(seg.text));
    } else {
      let piece = "";
      while (si < spans.length && spans[si].b <= offset) si++;
      for (let k = si; k < spans.length && spans[k].a < end; k++) {
        const a = Math.max(spans[k].a, offset);
        const b = Math.min(spans[k].b, end);
        const text = escapeHtml(seg.text.slice(a - offset, b - offset));
        const id = spans[k].id;
        piece +=
          id === null
            ? text
            : `<mark data-h="${escapeHtml(id)}">${text}</mark>`;
      }
      html += wrap(seg.tags, piece);
    }
    offset = end;
  }
  return html;
}

/** The same for a paragraph that is plain text. */
export function paintParagraph(
  text: string,
  marks: readonly Mark[] = [],
): string {
  return paintSegments([{ text, tags: [] }], marks);
}
