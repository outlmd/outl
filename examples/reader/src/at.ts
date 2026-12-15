/**
 * `at::` is where a highlight sits in the saved article: the index of the
 * paragraph (the block-level element the renderer numbers, counting from 0)
 * and, when only part of it was selected, a character range inside it.
 *
 *   `12`       the whole paragraph 12
 *   `12:40-118`  characters 40 up to 118 of paragraph 12
 *
 * Offsets count UTF-16 code units of the paragraph's rendered plain text, the
 * same unit `String.slice` and the DOM selection use. Anything else is not a
 * position: `parseAt` returns `null` and never throws.
 */

export interface At {
  para: number;
  /** Present together with `end`, and `start < end`. */
  start?: number;
  end?: number;
}

/** Upper bound that keeps a hostile property from becoming a huge loop. */
const MAX = 1_000_000;

export function parseAt(raw: string | undefined | null): At | null {
  if (typeof raw !== "string") return null;
  const m = /^(\d{1,7})(?::(\d{1,7})-(\d{1,7}))?$/.exec(raw.trim());
  if (!m) return null;
  const para = Number(m[1]);
  if (para > MAX) return null;
  if (m[2] === undefined) return { para };
  const start = Number(m[2]);
  const end = Number(m[3]);
  if (start >= end || end > MAX) return null;
  return { para, start, end };
}

export function formatAt(at: At): string {
  return at.start === undefined || at.end === undefined
    ? String(at.para)
    : `${at.para}:${at.start}-${at.end}`;
}
