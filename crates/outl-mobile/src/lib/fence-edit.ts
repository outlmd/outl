/**
 * Code-block edits behind the keyboard toolbar. Pure: offsets are
 * UTF-16 units, and `null` means there is nothing to do.
 */
import { fenceAt } from "@outl/shared/highlight";

export interface TextEdit {
  text: string;
  caret: number;
}

const INDENT = "  ";

/** Start of the caret's line, or `null` outside a fence body. */
function bodyLineStart(text: string, caret: number): number | null {
  const fence = fenceAt(text, caret);
  if (!fence) return null;
  const start = caret === 0 ? 0 : text.lastIndexOf("\n", caret - 1) + 1;
  return start === fence.start || start === fence.closeStart ? null : start;
}

export function indentCodeLine(text: string, caret: number): TextEdit | null {
  const start = bodyLineStart(text, caret);
  if (start === null) return null;
  return {
    text: text.slice(0, start) + INDENT + text.slice(start),
    caret: caret + INDENT.length,
  };
}

export function outdentCodeLine(text: string, caret: number): TextEdit | null {
  const start = bodyLineStart(text, caret);
  if (start === null) return null;
  const removed = /^ {0,2}/.exec(text.slice(start))![0].length;
  if (removed === 0) return null;
  return {
    text: text.slice(0, start) + text.slice(start + removed),
    caret: Math.max(start, caret - removed),
  };
}

/** Closes the caret's fence if it is still open and moves to the end. */
export function closeFence(text: string, caret: number): TextEdit | null {
  const fence = fenceAt(text, caret);
  if (!fence) return null;
  let next = text;
  if (fence.closeStart === null) next += (text.endsWith("\n") ? "" : "\n") + fence.marker;
  return { text: next, caret: next.length };
}
