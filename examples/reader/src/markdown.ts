/**
 * A small Markdown renderer for saved articles.
 *
 * The input is untrusted web content, so nothing in it ever becomes markup:
 * every character that reaches the output goes through `escapeHtml`, and the
 * subset below is recognised on the *text*, not on HTML. There are no `href`s
 * (a link is a quiet `<span class="link">`; the frame cannot navigate), no
 * remote images (the frame's CSP only allows `data:`) and no raw HTML.
 *
 * What counts as a paragraph, and gets `data-i="N"` (0-based, document order):
 * every `p`, heading, list item (`li`, flat: nesting is a `--d` depth, so a
 * list item never contains another counted element), code block (`pre`), image
 * placeholder (`figure.img`) and table row (`p.row`). Wrappers (`ul`, `ol`,
 * `blockquote`) and `hr` are not counted. `paragraphs[N]` is exactly the
 * `textContent` of the element carrying `data-i="N"`, in UTF-16 code units:
 * the unit an `at::` range is measured in.
 *
 * A leading heading that repeats the page title is not drawn (the view prints
 * the title itself), but it still takes index 0: `paragraphs[0]` is `""`, no
 * element carries `data-i="0"` and the next one is `data-i="1"`. Counting it
 * keeps every `at::` saved before the drop pointing at the same passage.
 *
 * Every pass is linear in the input, apart from emphasis matching, which is
 * bounded by a nesting depth and skipped for a single paragraph over
 * `MAX_INLINE` characters. Junk input never throws.
 */

import {
  paintSegments,
  segsText,
  type Mark,
  type Seg,
  type Tag,
} from "./paint";

const MAX_INLINE = 5_000;
const MAX_DEPTH = 4;
const MAX_QUOTE_DEPTH = 3;

type Item =
  | { t: "raw"; html: string }
  | { t: "text"; tag: string; attr: string; segs: Seg[] };

// ---- inline ---------------------------------------------------------------

const PUNCT = /[!-/:-@[-`{-~]/;
const isSpace = (c: string | undefined): boolean =>
  c === undefined || /\s/.test(c);
const isWord = (c: string | undefined): boolean =>
  c !== undefined && /[\p{L}\p{N}]/u.test(c);

/** Index of the `]` that closes the `[` at `open`, honouring nesting; -1 if none. */
function closeBracket(s: string, open: number): number {
  let depth = 0;
  for (let i = open; i < s.length; i++) {
    const c = s[i];
    if (c === "\\") i++;
    else if (c === "[") depth++;
    else if (c === "]" && --depth === 0) return i;
  }
  return -1;
}

/** Index just past the `)` of a `(url "title")` that starts at `open`; -1 if none. */
function closeParen(s: string, open: number): number {
  let depth = 0;
  for (let i = open; i < s.length; i++) {
    const c = s[i];
    if (c === "\\") i++;
    else if (c === "(") depth++;
    else if (c === ")" && --depth === 0) return i + 1;
    else if (c === "\n") return -1;
  }
  return -1;
}

function pushText(out: Seg[], text: string, tags: readonly Tag[]): void {
  if (text === "") return;
  const last = out[out.length - 1];
  if (
    last &&
    last.tags.length === tags.length &&
    last.tags.every((t, i) => t === tags[i])
  ) {
    last.text += text;
  } else {
    out.push({ text, tags });
  }
}

/** Find a closing delimiter for emphasis: not after a space, not inside a word for `_`. */
function findCloser(s: string, from: number, d: string): number {
  for (let i = s.indexOf(d, from); i !== -1; i = s.indexOf(d, i + 1)) {
    if (isSpace(s[i - 1])) continue;
    if (d[0] === "_" && isWord(s[i + d.length])) continue;
    if (d.length === 1 && (s[i + 1] === d || s[i - 1] === d)) continue;
    return i;
  }
  return -1;
}

function parseInline(
  s: string,
  tags: readonly Tag[],
  out: Seg[],
  depth: number,
): void {
  let buf = "";
  const flush = (): void => {
    pushText(out, buf, tags);
    buf = "";
  };
  let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c === "\\" && i + 1 < s.length && PUNCT.test(s[i + 1])) {
      buf += s[i + 1];
      i += 2;
      continue;
    }
    if (c === "`") {
      let n = 1;
      while (s[i + n] === "`") n++;
      const fence = "`".repeat(n);
      const end = s.indexOf(fence, i + n);
      if (end !== -1 && s[end + n] !== "`") {
        flush();
        pushText(out, s.slice(i + n, end).trim(), [...tags, "code"]);
        i = end + n;
        continue;
      }
      buf += fence;
      i += n;
      continue;
    }
    const isImg = c === "!" && s[i + 1] === "[";
    if ((c === "[" || isImg) && depth < MAX_DEPTH) {
      const open = isImg ? i + 1 : i;
      const close = closeBracket(s, open);
      if (close !== -1 && s[close + 1] === "(") {
        const after = closeParen(s, close + 1);
        if (after !== -1) {
          flush();
          const label = s.slice(open + 1, close);
          if (isImg) pushText(out, label.trim() || "image", [...tags, "img"]);
          else parseInline(label, [...tags, "link"], out, depth + 1);
          i = after;
          continue;
        }
      }
    }
    if ((c === "*" || c === "_" || c === "~") && depth < MAX_DEPTH) {
      const d = s.startsWith(c + c, i) ? c + c : c;
      const okOpen =
        !isSpace(s[i + d.length]) &&
        (c !== "_" || !isWord(s[i - 1])) &&
        (c !== "~" || d.length === 2);
      let close = okOpen ? findCloser(s, i + d.length + 1, d) : -1;
      // `***both***`: the inner pair closes first, the outer takes the last two.
      if (close !== -1 && d.length === 2) while (s[close + 2] === c) close++;
      if (close !== -1) {
        flush();
        const tag: Tag = c === "~" ? "del" : d.length === 2 ? "strong" : "em";
        parseInline(
          s.slice(i + d.length, close),
          [...tags, tag],
          out,
          depth + 1,
        );
        i = close + d.length;
        continue;
      }
      buf += d;
      i += d.length;
      continue;
    }
    buf += c;
    i++;
  }
  flush();
}

/** The segments of one line of inline Markdown. */
export function inlineSegs(src: string): Seg[] {
  const out: Seg[] = [];
  if (src.length > MAX_INLINE) pushText(out, src, []);
  else parseInline(src, [], out, 0);
  return out;
}

// ---- blocks ---------------------------------------------------------------

const FENCE = /^ {0,3}(`{3,}|~{3,})/;
const HEADING = /^ {0,3}(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/;
const HR = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
const LIST = /^([ \t]*)([-*+]|\d{1,9}[.)])[ \t]+(.*)$/;
const QUOTE = /^ {0,3}>[ \t]?(.*)$/;
const ROW = /^\s*\|.*\|\s*$/;

const indentOf = (line: string): number =>
  line.replace(/\t/g, "    ").search(/\S|$/);
const blank = (line: string): boolean => line.trim() === "";

function startsBlock(line: string): boolean {
  return (
    FENCE.test(line) ||
    HEADING.test(line) ||
    HR.test(line) ||
    QUOTE.test(line) ||
    LIST.test(line) ||
    ROW.test(line)
  );
}

function textItem(tag: string, src: string, attr = ""): Item {
  return { t: "text", tag, attr, segs: inlineSegs(src) };
}

function parseBlocks(lines: string[], items: Item[], quoteDepth: number): void {
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (blank(line)) {
      i++;
      continue;
    }
    const fence = FENCE.exec(line);
    if (fence) {
      const body: string[] = [];
      for (
        i++;
        i < lines.length &&
        !(
          lines[i].trim().startsWith(fence[1]) &&
          /^[`~]+\s*$/.test(lines[i].trim())
        );
        i++
      ) {
        body.push(lines[i]);
      }
      i++;
      items.push({
        t: "text",
        tag: "pre",
        attr: "",
        segs: [{ text: body.join("\n"), tags: [] }],
      });
      continue;
    }
    if (indentOf(line) >= 4) {
      const body: string[] = [];
      while (
        i < lines.length &&
        (indentOf(lines[i]) >= 4 ||
          (blank(lines[i]) && indentOf(lines[i + 1] ?? "") >= 4))
      ) {
        body.push(lines[i].replace(/\t/g, "    ").slice(4));
        i++;
      }
      items.push({
        t: "text",
        tag: "pre",
        attr: "",
        segs: [{ text: body.join("\n"), tags: [] }],
      });
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      items.push(textItem(`h${heading[1].length}`, heading[2]));
      i++;
      continue;
    }
    if (HR.test(line)) {
      items.push({ t: "raw", html: "<hr>" });
      i++;
      continue;
    }
    if (QUOTE.test(line)) {
      const inner: string[] = [];
      for (; i < lines.length && QUOTE.test(lines[i]); i++)
        inner.push(QUOTE.exec(lines[i])?.[1] ?? "");
      items.push({ t: "raw", html: "<blockquote>" });
      if (quoteDepth < MAX_QUOTE_DEPTH)
        parseBlocks(inner, items, quoteDepth + 1);
      else items.push(textItem("p", inner.join(" ")));
      items.push({ t: "raw", html: "</blockquote>" });
      continue;
    }
    if (LIST.test(line)) {
      i = parseList(lines, i, items);
      continue;
    }
    if (ROW.test(line)) {
      for (; i < lines.length && ROW.test(lines[i]); i++) {
        const cells = lines[i]
          .trim()
          .replace(/^\||\|$/g, "")
          .split("|")
          .map((c) => c.trim());
        if (cells.every((c) => /^:?-{2,}:?$/.test(c))) continue;
        items.push(
          textItem(
            "p",
            cells.filter((c) => c !== "").join(" | "),
            ' class="row"',
          ),
        );
      }
      continue;
    }
    const para: string[] = [];
    for (
      ;
      i < lines.length &&
      !blank(lines[i]) &&
      (para.length === 0 || !startsBlock(lines[i]));
      i++
    ) {
      para.push(lines[i].trim());
    }
    items.push(textItem("p", para.join(" ")));
  }
}

/** One run of list lines becomes one `ul`/`ol` of flat `li`s. Returns the next line index. */
function parseList(lines: string[], start: number, items: Item[]): number {
  const first = LIST.exec(lines[start]);
  const ordered = /\d/.test(first?.[2] ?? "");
  const stack: number[] = [];
  items.push({ t: "raw", html: ordered ? "<ol>" : "<ul>" });
  let i = start;
  while (i < lines.length) {
    const m = LIST.exec(lines[i]);
    if (!m) break;
    const indent = indentOf(m[1] + "x");
    while (stack.length > 0 && stack[stack.length - 1] > indent) stack.pop();
    if (stack.length === 0 || stack[stack.length - 1] < indent)
      stack.push(indent);
    const depth = Math.min(stack.length - 1, 6);
    const num = /^\d+/.exec(m[2]);
    const kind = num ? "o" : "u";
    const text = [m[3].trim()];
    for (
      i++;
      i < lines.length &&
      !blank(lines[i]) &&
      !LIST.test(lines[i]) &&
      !startsBlock(lines[i]);
      i++
    ) {
      text.push(lines[i].trim());
    }
    const value = num ? ` value="${Number(num[0].slice(0, 9))}"` : "";
    items.push(
      textItem(
        "li",
        text.join(" "),
        ` class="${kind}" style="--d:${depth}"${value}`,
      ),
    );
    // A single blank line between items keeps the list going.
    if (i + 1 < lines.length && blank(lines[i]) && LIST.test(lines[i + 1])) i++;
  }
  items.push({ t: "raw", html: ordered ? "</ol>" : "</ul>" });
  return i;
}

/** A line that is only an image becomes a figure block instead of an inline span. */
function liftImages(items: Item[]): void {
  for (const it of items) {
    if (
      it.t === "text" &&
      it.tag === "p" &&
      it.segs.length === 1 &&
      it.segs[0].tags.length === 1 &&
      it.segs[0].tags[0] === "img"
    ) {
      it.tag = "figure";
      it.attr = ' class="img"';
      it.segs = [{ text: it.segs[0].text, tags: [] }];
    }
  }
}

/** Trim, collapse whitespace, ignore case and trailing punctuation. */
function normTitle(s: string): string {
  return s.replace(/\s+/g, " ").toLowerCase().replace(/[\p{P}\s]+$/u, "").trim();
}

/** True when two titles are the same up to case, spacing and trailing punctuation. */
export function sameTitle(a: string, b: string): boolean {
  const n = normTitle(a);
  return n !== "" && n === normTitle(b);
}

/**
 * Render `md` to HTML. `marks` maps a paragraph index to the highlights to
 * paint inside it. `paragraphs[N]` is the text of the element with `data-i="N"`.
 */
export function renderMarkdown(
  md: string,
  marks?: ReadonlyMap<number, readonly Mark[]>,
  opts?: { title?: string },
): { html: string; paragraphs: string[]; titleDropped: boolean } {
  const items: Item[] = [];
  try {
    parseBlocks(String(md).replace(/\r\n?/g, "\n").split("\n"), items, 0);
  } catch {
    items.length = 0;
  }
  liftImages(items);
  const first = items[0];
  const titleDropped =
    opts?.title !== undefined &&
    first?.t === "text" &&
    /^h[1-6]$/.test(first.tag) &&
    sameTitle(segsText(first.segs), opts.title);
  const paragraphs: string[] = [];
  let html = "";
  for (const it of items) {
    if (it.t === "raw") {
      html += it.html;
      continue;
    }
    const n = paragraphs.length;
    if (titleDropped && n === 0) {
      paragraphs.push("");
      continue;
    }
    paragraphs.push(segsText(it.segs));
    const inner = paintSegments(it.segs, marks?.get(n) ?? []);
    const body = it.tag === "pre" ? `<code>${inner}</code>` : inner;
    html += `<${it.tag} data-i="${n}"${it.attr}>${body}</${it.tag}>`;
  }
  return { html, paragraphs, titleDropped };
}
