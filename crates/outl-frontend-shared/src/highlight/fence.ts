/**
 * Detect a fenced code block in a block's raw text.
 *
 * Loose mirror of `outl_md::lang::extract_fence`-style logic in the
 * frontend: we only need "is this a code block I can render and
 * (maybe) run?" plus its language tag. The backend re-detects on
 * `run_code_block`, so a false-positive here is harmless — the
 * backend bounces it.
 *
 * Lives in `@outl/shared/highlight` so both clients consume the
 * same detector before handing the result to `<HighlightedCode />`.
 */
export interface FenceParts {
  /** Info string after the opener backticks (`python`, `lisp`, …). */
  language: string;
  /** Inner source between opener and closer, with no trailing `\n`. */
  body: string;
}

// `:` is allowed in the info string so a callable-template fence
// (` ```call:<name> `) is detected as a code block, not left as raw
// text. The backend's `extract_fence` takes the same first-token info
// string, so the two stay consistent.
const FENCE_RE = /^```([A-Za-z0-9_+\-#:]*)\n([\s\S]*?)\n```\s*$/;

export function detectFence(text: string): FenceParts | null {
  const m = text.match(FENCE_RE);
  if (!m) return null;
  return {
    language: m[1] || "text",
    body: m[2],
  };
}

/** A fence located inside a block's text. Offsets are UTF-16 units. */
export interface FenceSpan {
  marker: "```" | "~~~";
  /** Start of the opener line. */
  start: number;
  /** End of the closer line, or of the text while unclosed. */
  end: number;
  /** Start of the first body line. */
  bodyStart: number;
  /** Start of the closer line, `null` while unclosed. */
  closeStart: number | null;
}

/** Mirror `outl_md::fence_marker` on a trimmed line. */
export function fenceMarker(line: string): FenceSpan["marker"] | null {
  if (line.startsWith("```")) return "```";
  if (line.startsWith("~~~")) return "~~~";
  return null;
}

/**
 * The fence the caret sits in, delimiter lines included. Unlike
 * `detectFence` this also answers for a fence still being typed: it
 * counts as soon as the opener line has a newline after it.
 */
export function fenceAt(text: string, caret: number): FenceSpan | null {
  if (!text.includes("```") && !text.includes("~~~")) return null;
  let offset = 0;
  let open: Pick<FenceSpan, "marker" | "start" | "bodyStart"> | null = null;
  for (const line of text.split("\n")) {
    const end = offset + line.length;
    const trimmed = line.trim();
    const marker = fenceMarker(trimmed);
    if (!open) {
      if (marker && end < text.length) {
        open = { marker, start: offset, bodyStart: end + 1 };
      }
    } else if (marker === open.marker && /^(?:`+|~+)$/.test(trimmed)) {
      if (caret >= open.start && caret <= end) {
        return { ...open, end, closeStart: offset };
      }
      open = null;
    }
    offset = end + 1;
  }
  if (open && caret >= open.start) {
    return { ...open, end: text.length, closeStart: null };
  }
  return null;
}
