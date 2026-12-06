/**
 * Neighbour lookup inside the journal stream's slug list.
 *
 * The list comes from Rust (`journal_spine`), newest first, and already
 * holds only the days worth showing. Stepping is a position lookup in
 * it: no date arithmetic here, because "the previous day" in the stream
 * is the previous day *with content*, which only Rust knows.
 */

export type StreamDir = "newer" | "older";

/** The slug one step from `focused` in `dir`, or `null` at an end or when `focused` is not listed. */
export function streamStep(slugs: readonly string[], focused: string, dir: StreamDir): string | null {
  const at = slugs.indexOf(focused);
  if (at < 0) return null;
  return slugs[dir === "older" ? at + 1 : at - 1] ?? null;
}
