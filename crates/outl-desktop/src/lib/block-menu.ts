/**
 * What the right-click menu on an outline row offers, by what is under
 * the pointer.
 *
 * - **A row in the Visual range:** Copy, Indent, Outdent, Delete, the
 *   same handlers the `y` / `>` / `<` / `d` chords and the batch toolbar
 *   fire.
 * - **A link:** Open link, Copy link address.
 * - **A `[[ref]]` or a `#tag`:** open it, copy it.
 * - **Anywhere else on the row:** Copy block ref, Copy block embed.
 *
 * Every menu but the range's leads with the OS Copy when text is
 * selected, the one row the webview's own menu used to give for free.
 *
 * A row whose callback the host did not wire is left out, never drawn
 * as a row that does nothing. Labels are `@outl/shared/context-actions`'.
 */
import type { BlockNode } from "@outl/shared/api/types";
import {
  contextActionLabel,
  isDestructiveAction,
  type ContextActionId,
  type InlineTarget,
} from "@outl/shared/context-actions";
import { visualRangeSet } from "@outl/shared/outline";

import type { BlockCallbacks } from "../components/block-callbacks";
import { askConfirm } from "./confirm";
import type { NativeMenuRow } from "./native-menu";
import { writeOsClipboard } from "./os-clipboard";
import type { ActionHandlers } from "./shortcuts";
import { appState, setAppState } from "./store";

type RangeHandlers = Pick<
  ActionHandlers,
  "YankRange" | "IndentVisualRange" | "OutdentVisualRange" | "DeleteRange"
>;

/**
 * The dispatcher's handler map, registered by the shell once it is
 * built. A row has no other path to it, and firing the same handlers
 * the chords fire is what keeps a menu row and a key from drifting.
 */
let rangeHandlers: RangeHandlers | null = null;

export function setRangeMenuHandlers(next: RangeHandlers | null): void {
  rangeHandlers = next;
}

export interface BlockMenuContext {
  blockId: string;
  cb: Pick<
    BlockCallbacks,
    "onCopyBlockRef" | "onCopyBlockEmbed" | "onLinkClick" | "onRefClick" | "onTagClick"
  >;
  /** The row sits in the current Visual range. */
  inVisualRange: boolean;
  /** Text is selected in the webview, so the OS Copy has something. */
  hasTextSelection: boolean;
  /** The link, ref or tag under the pointer. */
  target: InlineTarget | null;
}

function row(id: ContextActionId, onSelect: () => void): NativeMenuRow {
  return {
    id,
    label: contextActionLabel(id),
    destructive: isDestructiveAction(id),
    onSelect,
  };
}

function reportError(e: unknown): void {
  setAppState("lastError", e instanceof Error ? e.message : String(e));
}

function copyText(text: string): () => void {
  return () => void writeOsClipboard(text).catch(reportError);
}

/** The rows for one right-click, in the order they are drawn. */
export function blockMenuRows(ctx: BlockMenuContext): NativeMenuRow[] {
  if (ctx.inVisualRange) return rangeRows();
  const rows: NativeMenuRow[] = ctx.hasTextSelection ? [{ predefined: "Copy" }] : [];
  const target = ctx.target;
  if (target) return [...rows, ...inlineRows(ctx, target)];
  const { onCopyBlockRef, onCopyBlockEmbed } = ctx.cb;
  if (onCopyBlockRef) rows.push(row("copyBlockRef", () => onCopyBlockRef(ctx.blockId)));
  if (onCopyBlockEmbed) rows.push(row("copyBlockEmbed", () => onCopyBlockEmbed(ctx.blockId)));
  return rows;
}

function inlineRows(ctx: BlockMenuContext, target: InlineTarget): NativeMenuRow[] {
  switch (target.kind) {
    case "link": {
      const open = ctx.cb.onLinkClick;
      return [
        ...(open ? [row("openLink", () => open(target.href))] : []),
        row("copyLinkAddress", copyText(target.href)),
      ];
    }
    case "ref":
      return [
        row("openRef", () => ctx.cb.onRefClick(target.target)),
        row("copyRef", copyText(`[[${target.target}]]`)),
      ];
    case "tag":
      return [
        row("openTag", () => ctx.cb.onTagClick(target.tag)),
        row("copyTag", copyText(target.tag)),
      ];
  }
}

function rangeRows(): NativeMenuRow[] {
  const h = rangeHandlers;
  if (!h) return [];
  const fire = (run: (() => void | Promise<void>) | undefined) => () =>
    void Promise.resolve(run?.()).catch(reportError);
  const rows: NativeMenuRow[] = [];
  if (h.YankRange) rows.push(row("copyRange", fire(h.YankRange)));
  if (h.IndentVisualRange) rows.push(row("indent", fire(h.IndentVisualRange)));
  if (h.OutdentVisualRange) rows.push(row("outdent", fire(h.OutdentVisualRange)));
  const del = h.DeleteRange;
  if (del) rows.push(row("delete", () => void confirmRangeDelete(del).catch(reportError)));
  return rows;
}

/**
 * Delete asks first when a selected block carries children, the same
 * rule the batch toolbar applies: a click can take a folded subtree the
 * user never saw.
 */
async function confirmRangeDelete(run: () => void | Promise<void>): Promise<void> {
  const set = visualRangeSet(appState.visualAnchorId, appState.selectedBlockId, appState.outline);
  if (!set) return;
  if (rangeHasNestedChildren(set, appState.outline)) {
    const ok = await askConfirm({
      message:
        `Delete ${set.size} block(s)?\n\n` +
        `Some of them have nested children that will be deleted too.`,
      confirmLabel: "Delete",
      label: "Delete blocks",
      destructive: true,
    });
    if (!ok) return;
  }
  await run();
}

/** Does any block in `set` have children, folded or not? */
export function rangeHasNestedChildren(set: Set<string>, nodes: BlockNode[]): boolean {
  return nodes.some(
    (n) => (set.has(n.id) && n.children.length > 0) || rangeHasNestedChildren(set, n.children),
  );
}
