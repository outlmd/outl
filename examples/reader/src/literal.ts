/**
 * Make article text safe to write into a block.
 *
 * A quote taken from an article is the author's text, not the user's, so
 * outl markup inside it (`[[x]]`, `((blk-…))`, `#tag`, `![[page]]`,
 * `!((blk-…))`, `[[@person]]`) must not become a link, tag, reference or embed
 * in the user's graph.
 *
 * The outl dialect has no backslash escape in inline text, and a zero width
 * joiner would break search and copy. The one thing the tokenizer leaves
 * alone is a code span, so each offending token is wrapped in single
 * backticks. The source of truth for what counts as a token is
 * `crates/outl-md/src/inline.rs::match_one` and the matchers it calls
 * (`reference.rs`, `emphasis.rs::try_code`, `link.rs`); this is a scan that
 * claims the same text in the same order.
 */

const TAG = /^#[\p{L}\p{N}_/-]+/u;
/** `outl_md::sidecar::REF_HANDLE_TAIL_LEN`: the shortest tail of a block handle. */
const HANDLE_TAIL_LEN = 6;
const HANDLE = new RegExp(`^blk-[a-z0-9]{${HANDLE_TAIL_LEN},}$`);
/** `link.rs::URL_OPENERS`, plus whitespace and the start of the text. */
const URL_OPENERS = "([\"'";

/** Length of a `scheme://` prefix at the start of `s`, or 0. */
function schemeLen(s: string): number {
  const m = /^[A-Za-z][A-Za-z0-9+.-]*:\/\//.exec(s);
  return m ? m[0].length : 0;
}

/** The token `((handle))` or `[[name]]` opening at `s`, as its full source, or null. */
function refAt(s: string): string | null {
  if (s.startsWith("[[")) {
    const close = s.indexOf("]]", 2);
    const name = close < 0 ? "" : s.slice(2, close);
    return name !== "" && !name.includes("\n") ? s.slice(0, close + 2) : null;
  }
  if (s.startsWith("((")) {
    const close = s.indexOf("))", 2);
    return close >= 0 && HANDLE.test(s.slice(2, close))
      ? s.slice(0, close + 2)
      : null;
  }
  return null;
}

/** Where the URL starting at `i` ends: a bare URL stops at whitespace, `<`, `>` or a backtick. */
function urlEnd(text: string, i: number): number {
  let j = i + schemeLen(text.slice(i));
  while (j < text.length && !/[\s<>`]/.test(text[j] as string)) j++;
  return j;
}

/**
 * `text` with every token the outl tokenizer would turn into a link, tag,
 * reference or embed written as a code span. Text with none is returned as is.
 */
export function literal(text: string): string {
  const out: string[] = [];
  // Backticks with no closer. A span we open later would pair with one of
  // these and hand the token back to the tokenizer, so they become `'`.
  let unpaired: number[] = [];
  const wrap = (token: string): void => {
    for (const k of unpaired) out[k] = "'";
    unpaired = [];
    out.push(`\`${token.replace(/`/g, "'")}\``);
  };

  let i = 0;
  while (i < text.length) {
    const c = text[i] as string;
    const rest = text.slice(i);
    const prev = i === 0 ? "" : (text[i - 1] as string);

    if (c === "`") {
      const j = text.indexOf("`", i + 1);
      if (j > i + 1 && !text.slice(i, j).includes("\n")) {
        out.push(text.slice(i, j + 1));
        i = j + 1;
      } else {
        unpaired.push(out.length);
        out.push(c);
        i++;
      }
      continue;
    }

    const startsUrl =
      schemeLen(rest) > 0 &&
      (prev === "" || /\s/.test(prev) || URL_OPENERS.includes(prev));
    if (startsUrl) {
      const j = urlEnd(text, i);
      out.push(text.slice(i, j));
      i = j;
      continue;
    }
    if (c === "<" && schemeLen(rest.slice(1)) > 0) {
      const m = /^<([^>\s<]+)>/.exec(rest);
      if (m) {
        out.push(m[0]);
        i += m[0].length;
        continue;
      }
    }

    const bang = c === "!" ? 1 : 0;
    const token = refAt(text.slice(i + bang));
    if (token !== null) {
      wrap(text.slice(i, i + bang + token.length));
      i += bang + token.length;
      continue;
    }
    if (c === "#") {
      const m = TAG.exec(rest);
      if (m) {
        wrap(m[0]);
        i += m[0].length;
        continue;
      }
    }
    out.push(c);
    i++;
  }
  return out.join("");
}

const WRAPPED = new RegExp(
  "`(!?\\[\\[[^`\\n]+?\\]\\]|!?\\(\\(blk-[a-z0-9]+\\)\\)|#[\\p{L}\\p{N}_/-]+)`",
  "gu",
);

/**
 * `literal`'s inverse, for showing a saved quote. Display only: what is
 * written and what is compared stays the neutralized text.
 */
export function readable(text: string): string {
  return text.replace(WRAPPED, "$1");
}
