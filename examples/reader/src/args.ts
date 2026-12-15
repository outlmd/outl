/**
 * Pure validators for command arguments. A bridge message is input like any
 * other, so every value is checked here before a handler acts on it, and none
 * of these needs a context to test.
 */

import { oneLine } from "./props";

export type Args = Record<string, unknown> | undefined;

/** Longest quote or note, in characters, after it is folded to one line. */
export const MAX_TEXT = 2000;
/** Highlights one article may hold: the bridge is rate limited, a loop is not infinite. */
export const MAX_HIGHLIGHTS = 500;
/** Progress is written at most every this many points. */
export const PROGRESS_STEP = 10;

export function isPlainObject(v: unknown): v is Record<string, unknown> {
  return v !== null && typeof v === "object" && !Array.isArray(v);
}

/** A page slug argument: a non-empty string of sane length. */
export function parseSlug(v: unknown): string | null {
  return typeof v === "string" && v.length > 0 && v.length <= 200 ? v : null;
}

/** A block id argument: an opaque token, never whitespace. */
export function parseBlockId(v: unknown): string | null {
  return typeof v === "string" && /^\S{1,64}$/.test(v) ? v : null;
}

/** A quote or a note: control characters and newlines fold to spaces, 1 to 2000 characters. */
export function parseLine(v: unknown): string | null {
  if (typeof v !== "string" || v.length > MAX_TEXT * 4) return null;
  const s = oneLine(v.replace(/[\u0000-\u001f\u007f]/g, " "));
  return s.length >= 1 && s.length <= MAX_TEXT ? s : null;
}

/** Progress argument: a finite number, rounded and held to 0..100. */
export function parseProgress(v: unknown): number | null {
  return typeof v === "number" && Number.isFinite(v)
    ? Math.min(100, Math.max(0, Math.round(v)))
    : null;
}

/** Progress is written every 10 points, at the end of the article and when the view says it is final. */
export function shouldWriteProgress(
  current: number,
  value: number,
  final: boolean,
): boolean {
  if (value === current) return false;
  return final || value === 100 || Math.abs(value - current) >= PROGRESS_STEP;
}
