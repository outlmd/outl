/**
 * Declared mirror of the matching half of `outl_md::search`, pinned by
 * `crates/outl-md/tests/fixtures/search_cases.json` (see
 * `search.parity.test.ts`). The rule: ignore case, split the query into
 * words, and every word must appear somewhere in the haystacks, in any
 * order. Ranking (exact, prefix, contains, scattered) stays in Rust, so
 * this helper only answers "does it match" for lists the client filters
 * over data Rust already sent. A list Rust ranks is not re-filtered here.
 */

// Rust's `char::is_whitespace` (Unicode White_Space). JS `\s` also matches
// U+FEFF, which Rust does not, so the class is spelled out.
const WS = "\\t\\n\\v\\f\\r \\u0085\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000";
const SPLIT = new RegExp(`[${WS}]+`, "u");
const TRIM = new RegExp(`^[${WS}]+|[${WS}]+$`, "gu");

export interface SearchQuery {
  /** The whole query, trimmed, lowercased, inner whitespace normalized. */
  readonly phrase: string;
  /** Distinct lowercase words, in the order the user typed them. */
  readonly terms: readonly string[];
}

/** Parse a raw query; `null` when it is blank (callers decide what blank means). */
export function searchQuery(raw: string): SearchQuery | null {
  const trimmed = raw.replace(TRIM, "").toLowerCase();
  if (!trimmed) return null;
  const words = trimmed.split(SPLIT);
  return { phrase: words.join(" "), terms: [...new Set(words)] };
}

/** True when every word of `q` occurs in at least one haystack, ignoring case. */
export function matchesQuery(q: SearchQuery, haystacks: readonly string[]): boolean {
  const lowered = haystacks.map((h) => h.toLowerCase());
  return q.terms.every((t) => lowered.some((h) => h.includes(t)));
}
