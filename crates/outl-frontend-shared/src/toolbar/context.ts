/** Which toolbar row the caret calls for. */
import { fenceAt } from "../highlight/fence";
import { tableSpanAt } from "../paste";
import type { ToolbarContext } from "./actions";

/** Pure. Code wins over table, so a pipe table typed inside a fence is
 *  code. Runs on every caret move, hence the early return. */
export function resolveToolbarContext(text: string, caretOffset: number): ToolbarContext {
  if (!text.includes("```") && !text.includes("|")) return "text";
  if (fenceAt(text, caretOffset)) return "code";
  if (tableSpanAt(text, caretOffset)) return "table";
  return "text";
}
