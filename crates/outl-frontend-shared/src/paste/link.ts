/**
 * Paste a URL over selected text and get `[text](url)`.
 *
 * Mirror of `outl_md::link_paste`, pinned by
 * `crates/outl-md/tests/link-paste-cases.json`. The Rust side is the
 * owner of the rule; this copy exists because `preventDefault()` has to
 * run synchronously inside the DOM `paste` event, so the decision cannot
 * wait for an IPC round trip. **Keep both in sync**: add a case to the
 * fixture, never to one suite alone.
 *
 * Both functions work on strings, never offsets, so the UTF-16 (webview)
 * versus char (TUI) difference never crosses the contract.
 */

/** Schemes that must never become a link target. Compared case-insensitively. */
export const BLOCKED_LINK_SCHEMES: readonly string[] = [
  "javascript",
  "data",
  "vbscript",
];

// Unicode White_Space, like Rust's `char::is_whitespace`. Not `.trim()`:
// that also strips U+FEFF, which Rust does not.
const EDGE_WS = /^\p{White_Space}+|\p{White_Space}+$/gu;
const LEADING_WS = /^\p{White_Space}*/u;
const TRAILING_WS = /\p{White_Space}*$/u;
const WS_OR_CONTROL = /[\p{White_Space}\p{Cc}]/u;
const SCHEME = /^[A-Za-z][A-Za-z0-9+.-]*$/;

/**
 * The clipboard as a link target, or `null` when it is not one.
 *
 * Accepts `mailto:x` and `scheme://x` with a single token and no
 * control characters; refuses {@link BLOCKED_LINK_SCHEMES}. `(`, `)`, `_`, `*` and `~`
 * come back percent-encoded: the markdown parser ends a link URL at the
 * first `)`, and the others can close an emphasis run opened before the
 * selection.
 */
export function pasteableUrl(clipboard: string): string | null {
  const url = clipboard.replace(EDGE_WS, "");
  if (url === "" || WS_OR_CONTROL.test(url)) return null;
  const colon = url.indexOf(":");
  if (colon < 0) return null;
  const scheme = url.slice(0, colon);
  if (!SCHEME.test(scheme)) return null;
  const lower = scheme.toLowerCase();
  if (BLOCKED_LINK_SCHEMES.includes(lower)) return null;
  const rest = url.slice(colon + 1);
  const ok = lower === "mailto" ? rest.length > 0 : rest.startsWith("//") && rest.length > 2;
  if (!ok) return null;
  return url
    .replace(/\(/g, "%28")
    .replace(/\)/g, "%29")
    .replace(/_/g, "%5F")
    .replace(/\*/g, "%2A")
    .replace(/~/g, "%7E");
}

function count(s: string, needle: string): number {
  return s.split(needle).length - 1;
}

/** `open` appears in `before` with no `close` after its last occurrence. */
function unclosed(before: string, open: string, close: string): boolean {
  const i = before.lastIndexOf(open);
  return i >= 0 && !before.slice(i).includes(close);
}

/** `before` ends inside a `#tag`, or right after its `#`. */
function inOpenTag(before: string): boolean {
  return /#[\p{L}\p{N}_/-]*$/u.test(before);
}

/** Mirror of `context_allows_link` (negated): true when a link would not stay one. */
function contextRefuses(before: string, after: string, url: string): boolean {
  if (before.endsWith("(") || before.endsWith("!")) return true;
  if (inOpenTag(before)) return true;
  if (unclosed(before, "[", "]") || unclosed(before, "](", ")")) return true;
  if (unclosed(before, "((", "))")) return true;
  if (url.includes("==") && count(before, "==") % 2 === 1) return true;
  if (after.startsWith("](") || after.startsWith("]]") || after.startsWith("))")) {
    return true;
  }
  return count(before, "```") % 2 === 1 || count(before, "`") % 2 === 1;
}

/**
 * The text that replaces **only** the selected range, or `null` for
 * "do nothing, let the normal paste run".
 *
 * Whitespace at the edges of the selection stays outside the label.
 */
export function linkOverSelection(
  before: string,
  selected: string,
  after: string,
  clipboard: string,
): string | null {
  const url = pasteableUrl(clipboard);
  if (url === null) return null;
  const leading = LEADING_WS.exec(selected)?.[0] ?? "";
  const core = selected.slice(leading.length);
  const trailing = TRAILING_WS.exec(core)?.[0] ?? "";
  const label = core.slice(0, core.length - trailing.length);
  if (label === "") return null;
  if (/[\n\r[\]#]/.test(label) || label.includes("((")) return null;
  if (pasteableUrl(label) !== null) return null;
  if (contextRefuses(before, after, url)) return null;
  return `${leading}[${label}](${url})${trailing}`;
}
