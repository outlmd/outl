import type { InlineToken } from "../api/types";

/**
 * A small stand-in for `outl_md::tokenize_owned`, good enough for the
 * fixture text the mock ships: `[[ref]]`, `((blk-x))`, `!((blk-x))`, `#tag`, `**bold**` and
 * `` `code` ``. Real workspaces never go through here; the backend
 * tokenizes them.
 */
export function tokenize(text: string): InlineToken[] {
  const out: InlineToken[] = [];
  const re = /!\(\((blk-[\w-]+)\)\)|\(\((blk-[\w-]+)\)\)|\[\[([^\]]+)\]\]|#([\w/-]+)|\*\*([^*]+)\*\*|`([^`]+)`/g;
  let last = 0;
  for (const m of text.matchAll(re)) {
    const at = m.index ?? 0;
    if (at > last) out.push({ kind: "plain", value: text.slice(last, at) });
    if (m[1] !== undefined) out.push({ kind: "embed", value: m[1] });
    else if (m[2] !== undefined) out.push({ kind: "blockref", value: m[2] });
    else if (m[3] !== undefined) out.push({ kind: "ref", value: m[3] });
    else if (m[4] !== undefined) out.push({ kind: "tag", value: m[4] });
    else if (m[5] !== undefined) out.push({ kind: "bold", inner: tokenize(m[5]) });
    else out.push({ kind: "code", value: m[6] ?? "" });
    last = at + m[0].length;
  }
  if (last < text.length) out.push({ kind: "plain", value: text.slice(last) });
  return out;
}
