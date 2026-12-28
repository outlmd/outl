/**
 * Block text to Anki field HTML: card tags out, clozes in, the rest escaped.
 *
 * The plugin gets raw block text and no tokens, so the few rules it needs from
 * `outl_md::inline` are mirrored here: what a tag is, what a highlight is, and
 * which spans hide both. Every other mark (`**bold**`, `[[page]]`) stays as the
 * user typed it.
 */

/** A fenced block. The line that closes it holds the marker alone; without one it runs to the end. */
const FENCE =
  /(?<![^\n])(?<fence>```|~~~)[^\n]*\n(?<code>[\s\S]*?)(?:(?<=\n)\k<fence>[`~]*(?![^\n])|$)/;

/**
 * Spans where a `#` or a `==` is plain text: fenced code, code, `[[page]]`, a
 * link, a URL.
 *
 * Nothing can stop a regex once it runs, and a block can hold a 50 KB line. So
 * a scan never crosses the place where the next one could start: no `[` inside
 * brackets, and a scheme is tried once per word.
 */
const OPAQUE = new RegExp(
  [
    FENCE.source,
    /`[^`\n]+`/.source,
    /!?\[\[[^[\]\n]+\]\]/.source,
    /!?\[[^[\]\n]*\]\([^()\n]*(?:\([^()\n]*\)[^()\n]*)*\)/.source,
    /(?<![a-zA-Z0-9+.-])[a-zA-Z][a-zA-Z0-9+.-]*:\/\/[^\s<>`]+/.source,
  ].join("|"),
);

/** A `#tag`, with the space before it so that removing one leaves no gap. */
const TAG = /(?<![ \t])[ \t]*#(?<tag>[\p{Alphabetic}\p{N}_/-]+)/u;

/** `==text==`: may cross lines, never starts or ends with a space, so `a == b` stays text. */
const HIGHLIGHT = /==(?!\s)(?<marked>(?:(?!==)[\s\S])+)(?<!\s)==/;

/** `{{c1::text}}`, `{{c1::text::hint}}` and `{{c1,2::text}}`, as Anki reads them. */
const CLOZE = /\{\{c(?<numbers>[\d,]+)::[\s\S]*?\}\}/;
/** The start of a cloze. One can sit inside another, where `CLOZE` sees only the outer one. */
const CLOZE_NUMBERS = /\{\{c([\d,]+)::/g;

const FENCES = new RegExp(FENCE.source, "g");
const TAGS = new RegExp(`${OPAQUE.source}|${TAG.source}`, "gu");
const HIGHLIGHTS = new RegExp(HIGHLIGHT.source, "g");
const FRONT_SPANS = new RegExp(`${CLOZE.source}|${OPAQUE.source}|${HIGHLIGHT.source}`, "g");

/** The names after `#card` in a text: `""` for `#card`, `"rust"` for `#card/rust`. */
export function cardTags(text: string): string[] {
  const names: string[] = [];
  for (const { groups } of text.matchAll(TAGS)) {
    const name = cardName(groups?.tag);
    if (name !== null) names.push(name);
  }
  return names;
}

/** The text without its card tags. Other tags are content and stay. */
export function stripCardTags(text: string): string {
  return text
    .replace(TAGS, (span, ...rest) => {
      const groups = rest.at(-1) as { tag?: string };
      return cardName(groups.tag) === null ? span : "";
    })
    .trim();
}

/** What follows `card` in a tag name, `null` when the tag is not a card tag. Case does not matter. */
function cardName(tag: string | undefined): string | null {
  const [head, ...rest] = (tag ?? "").split("/");
  return head?.toLowerCase() === "card" ? rest.join("/") : null;
}

export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** Text as field HTML: a line break is `<br>`, and fenced code keeps its indentation in a `<pre>`. */
export function toHtml(text: string): string {
  return replaceSpans(text, FENCES, inline, ({ groups }) => {
    const code = (groups?.code ?? "").replace(/\n$/, "");
    return `<pre><code>${escapeHtml(code)}</code></pre>`;
  });
}

/**
 * The front of a card, and whether it holds a cloze.
 *
 * `{{c1::…}}` keeps its number. Each `==highlight==` gets a number of its own,
 * counting up from the highest one written by hand. Where the two overlap, the
 * hand-written cloze wins and the `==` is dropped.
 */
export function frontHtml(text: string): { html: string; cloze: boolean } {
  let cloze = CLOZE.test(text);
  let last = 0;
  for (const [, numbers = ""] of text.matchAll(CLOZE_NUMBERS)) {
    last = Math.max(last, ...numbers.split(",").map(Number));
  }
  const html = replaceSpans(text, FRONT_SPANS, inline, (span) => {
    const { numbers, marked } = span.groups ?? {};
    if (numbers !== undefined) {
      return toHtml(span[0].replace(HIGHLIGHTS, "$<marked>"));
    }
    if (marked === undefined) return toHtml(span[0]);
    if (CLOZE.test(marked)) return toHtml(marked);
    cloze = true;
    last += 1;
    return `{{c${last}::${hideMarkers(toHtml(marked))}}}`;
  });
  return { html, cloze };
}

/** Anki splits a cloze at `::` (the hint) and ends it at `}}`, so `==std::vec==` would lose its second half. */
function hideMarkers(html: string): string {
  return html.replace(/::/g, ":&#58;").replace(/\}/g, "&#125;");
}

function inline(text: string): string {
  return escapeHtml(text).replace(/\n/g, "<br>");
}

/** Rebuild `text` from its `spans` and the gaps between them. */
function replaceSpans(
  text: string,
  spans: RegExp,
  gap: (text: string) => string,
  span: (match: RegExpExecArray) => string,
): string {
  let out = "";
  let at = 0;
  for (const match of text.matchAll(spans)) {
    out += gap(text.slice(at, match.index)) + span(match);
    at = match.index + match[0].length;
  }
  // A `<pre>` is a line of its own already.
  return (out + gap(text.slice(at))).replace(/<br>(?=<pre>)|(?<=<\/pre>)<br>/g, "");
}

/**
 * The form Anki stores: composed characters and no control characters.
 * Anything else comes back different and looks like an edit on every sync.
 */
export function storedForm(html: string): string {
  return html.replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, "").normalize("NFC");
}
