/**
 * Heading prefix helper for read-only block renderers.
 *
 * Same wire-format policy as the quote marker (`./quote`): the `# `
 * prefix lives **in the block's text**, and each client decides how to
 * draw it. A heading is 1 to 6 `#` followed by a space, so `#tag`, a
 * bare `#` and 7 or more `#` are ordinary text.
 *
 * Call it on the body `splitQuote` returns, so `> # Title` composes.
 */

import type { InlineToken } from "../api/types";

export type HeadingLevel = 1 | 2 | 3 | 4 | 5 | 6;

const HEADING_PREFIX = /^(#{1,6}) /;

/**
 * Split a block's text into `(level, body)`. `level` is `null` and
 * `body` is the untouched input when the text is not a heading.
 */
export function splitHeading(text: string): {
  level: HeadingLevel | null;
  body: string;
} {
  const match = HEADING_PREFIX.exec(text);
  if (!match) return { level: null, body: text };
  return {
    level: match[1].length as HeadingLevel,
    body: text.slice(match[0].length),
  };
}

/**
 * Strip the heading prefix from the **first** `Plain` token of a
 * tokenized block. A token left empty is dropped, so a bare `"# "`
 * reaches the caller's empty-line fallback. Returns the same array when
 * there is nothing to strip.
 */
export function stripHeadingFromTokens(tokens: InlineToken[]): InlineToken[] {
  const first = tokens[0];
  if (first?.kind !== "plain") return tokens;
  const { level, body } = splitHeading(first.value);
  if (level === null) return tokens;
  const rest = tokens.slice(1);
  return body ? [{ ...first, value: body }, ...rest] : rest;
}
