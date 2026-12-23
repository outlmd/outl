// Wrapping a selection in Markdown delimiters. Re-exported from
// `index.ts`, which stays the import path.
//
// The delimiter set of `wrapSelectionWithTyped` is mirrored by the
// TUI's `EditBuffer::wrap_selection`.

/** The new text, with the selection range on the wrapped inner text. */
export interface WrappedRange {
  value: string;
  start: number;
  end: number;
}

/**
 * Put `prefix` … `suffix` around `[start, end)`. An empty range comes
 * back collapsed between the two delimiters.
 */
export function wrapRange(
  value: string,
  start: number,
  end: number,
  prefix: string,
  suffix: string,
): WrappedRange {
  return {
    value:
      value.slice(0, start) +
      prefix +
      value.slice(start, end) +
      suffix +
      value.slice(end),
    start: start + prefix.length,
    end: end + prefix.length,
  };
}

/** Typed character → the closer it wraps a selection with. */
const CLOSERS = new Map([
  ["*", "*"],
  ["_", "_"],
  ["~", "~"],
  ["`", "`"],
  ["[", "]"],
]);

/**
 * What typing `typed` over the selection `[start, end)` does. Returns
 * `null` when the key keeps its default behaviour (no selection, or
 * not a delimiter). The inner text stays selected, so a second
 * keystroke yields `**bold**`, `~~strike~~` or `[[ref]]`.
 */
export function wrapSelectionWithTyped(
  value: string,
  start: number,
  end: number,
  typed: string,
): WrappedRange | null {
  const closer = CLOSERS.get(typed);
  if (closer === undefined || start >= end) return null;
  return wrapRange(value, start, end, typed, closer);
}
