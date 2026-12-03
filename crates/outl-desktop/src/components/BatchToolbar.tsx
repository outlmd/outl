import { Show } from "solid-js";

import { visualRangeSet } from "@outl/shared/outline";

import { rangeHasNestedChildren } from "../lib/block-menu";
import { askConfirm } from "../lib/confirm";
import { isMac } from "../lib/palette-results";
import type { ActionHandlers } from "../lib/shortcuts";
import { appState, visibleRoots } from "../lib/store";
import { BarButton, BarDivider, FloatingBar } from "./FloatingBar";

/**
 * Floating batch-operation toolbar for multi-block selection.
 *
 * Appears whenever a contiguous block range is selected — whether the
 * user reached it via vim's `V` or the non-vim `Shift+↑/↓` entry — so
 * the batch ops are discoverable without knowing the chords. It fires
 * the **same** `action-handlers` the keyboard dispatcher does (passed
 * in as `handlers`), so button and chord can never drift: the range
 * walking, bottom-up ordering, and `g v` capture all live once in
 * `action-handlers.ts`.
 *
 * Delete confirms first when any selected block has nested children —
 * a batch delete of collapsed subtrees is the one destructive path a
 * user can trigger without seeing what they're about to lose.
 */
/** The platform spelling of the move chord: the desktop never rewrites
 *  `Cmd` to `Ctrl`, so a title that says `⌘⇧` is wrong on Linux. */
function moveChord(arrow: string): string {
  return isMac() ? `⌘⇧${arrow}` : `Ctrl+Shift+${arrow}`;
}

export function BatchToolbar(props: { handlers: ActionHandlers }) {
  const rangeSet = () =>
    visualRangeSet(
      appState.visualAnchorId,
      appState.selectedBlockId,
      visibleRoots(),
    );
  const count = () => rangeSet()?.size ?? 0;
  const active = () => appState.mode === "vim-visual" && count() > 0;

  /** Does any block in the range carry children (a nested subtree the
   *  batch delete would take with it, possibly hidden behind a fold)?
   *  The right-click menu's Delete asks the same function, so the two
   *  cannot disagree about when to confirm. */
  function anyHasDescendants(): boolean {
    const set = rangeSet();
    return set ? rangeHasNestedChildren(set, appState.outline) : false;
  }

  const run = (kind: keyof ActionHandlers) => () => {
    void props.handlers[kind]?.();
  };

  async function onDelete() {
    if (anyHasDescendants()) {
      const ok = await askConfirm({
        message:
          `Delete ${count()} block(s)?\n\n` +
          `Some of them have nested children that will be deleted too.`,
        confirmLabel: "Delete",
        label: "Delete blocks",
        destructive: true,
      });
      if (!ok) return;
    }
    void props.handlers.DeleteRange?.();
  }

  return (
    <Show when={active()}>
      <FloatingBar>
        <span class="px-2 text-chrome font-medium text-(--color-outl-fg)">
          {count()} selected
        </span>
        <BarDivider />
        <BarButton label="Indent" title="Indent range (>)" onClick={run("IndentVisualRange")} />
        <BarButton
          label="Outdent"
          title="Outdent range (<)"
          onClick={run("OutdentVisualRange")}
        />
        <BarButton label="↑" title={`Move range up (${moveChord("↑")})`} onClick={run("MoveVisualRangeUp")} />
        <BarButton label="↓" title={`Move range down (${moveChord("↓")})`} onClick={run("MoveVisualRangeDown")} />
        <BarButton
          label="Delete"
          title="Delete range (Delete)"
          onClick={() => void onDelete()}
          danger
        />
        <BarDivider />
        <BarButton label="Done" title="Clear selection (Esc)" onClick={run("ExitInsert")} />
      </FloatingBar>
    </Show>
  );
}
