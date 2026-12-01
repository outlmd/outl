import { type Accessor, createSignal } from "solid-js";

import { resolveInsertCommand } from "@outl/shared/api/commands";
import {
  type SlashContext,
  applySlashContext,
  insertText,
} from "@outl/shared/autocomplete";
import { DATE_PICK_NEEDS_TODAY, type PickMove, stepSlug } from "@outl/shared/date-picker";

/** What the `/date` picker needs from the editor it opens inside.
 *  Accessors, for the reason `BlockSuggestDeps` gives. */
export interface BlockDatePickDeps {
  /** The live textarea, or `undefined` before it mounts. */
  textarea: () => HTMLTextAreaElement | undefined;
  /** Write the draft signal the textarea is bound to. */
  setText: (value: string) => void;
  /** The backend's journal day (`appState.todaySlug`), never the
   *  machine clock: `null` until the backend has answered. */
  todaySlug: () => string | null;
  /** Put a failure on the status line. */
  onError: (message: string) => void;
}

export interface BlockDatePick {
  open: Accessor<boolean>;
  /** The highlighted day, as a journal slug. */
  cursor: Accessor<string>;
  /** Accept a `picks_date` slash row: remove the `/token` and open on today. */
  begin: (ctx: SlashContext, commandId: string) => void;
  /** `true` when the picker consumed the keystroke. */
  handleKey: (e: KeyboardEvent) => boolean;
  /** Insert `slug`'s text at the textarea's caret. */
  pick: (slug: string) => Promise<void>;
  close: () => void;
}

/** The desktop's key map. Chrome, so it lives here, not in
 *  `@outl/shared/date-picker`; the TUI keeps its own (`h`/`j`/`k`/`l`). */
const MOVES: Record<string, PickMove> = {
  ArrowLeft: { kind: "days", by: -1 },
  ArrowRight: { kind: "days", by: 1 },
  ArrowUp: { kind: "days", by: -7 },
  ArrowDown: { kind: "days", by: 7 },
  PageUp: { kind: "months", by: -1 },
  PageDown: { kind: "months", by: 1 },
  t: { kind: "today" },
};

/** A bare modifier press is the start of a chord, not a key of its own. */
const MODIFIERS = new Set(["Shift", "Control", "Alt", "Meta", "CapsLock"]);

/**
 * The `/date` picker's state: which day is highlighted, and where the
 * picked text goes.
 *
 * Two facts are deliberately not owned here. The text a day inserts is
 * `resolveInsertCommand(command, slug)` (`outl_actions::insert`), so no
 * client formats `[[YYYY-MM-DD]]`; and the cursor arithmetic is
 * `stepSlug`, the declared mirror of `outl_actions::date_picker`.
 *
 * The block is never committed while the picker is open: a pick is a
 * splice like any keystroke, and the user goes on typing after it.
 *
 * Must be called during component setup — it creates signals.
 */
export function createBlockDatePick(deps: BlockDatePickDeps): BlockDatePick {
  const [open, setOpen] = createSignal(false);
  const [cursor, setCursor] = createSignal("");
  let command = "";

  function close() {
    if (open()) setOpen(false);
  }

  /** Write `value` to both the draft and the textarea, caret included,
   *  in one frame (see `applyPaste` in `BlockEditor` for why both). */
  function write(ta: HTMLTextAreaElement, value: string, at: number) {
    deps.setText(value);
    ta.value = value;
    ta.setSelectionRange(at, at);
  }

  function begin(ctx: SlashContext, commandId: string) {
    const ta = deps.textarea();
    if (!ta) return;
    const removed = applySlashContext(ta.value, ctx, "");
    write(ta, removed.value, removed.caret);
    const today = deps.todaySlug();
    if (!today) {
      deps.onError(DATE_PICK_NEEDS_TODAY);
      return;
    }
    command = commandId;
    setCursor(today);
    setOpen(true);
  }

  /**
   * The link goes where the caret is when the pick starts, read off
   * the textarea rather than remembered from `begin`: focus never
   * leaves it while the picker is open, so a click in the text moves
   * the caret and the pick follows it.
   *
   * Anything typed during the resolve round-trip went in at that same
   * caret, so it stays after the link, and the caret stays after it.
   */
  async function pick(slug: string) {
    close();
    const at = deps.textarea()?.selectionStart ?? 0;
    let text: string;
    try {
      text = await resolveInsertCommand(command, slug);
    } catch (err) {
      deps.onError(err instanceof Error ? err.message : String(err));
      return;
    }
    // The editor may have committed and unmounted while the catalog
    // answered; its draft is gone, so there is nothing to splice into.
    const ta = deps.textarea();
    if (!ta || !ta.isConnected) return;
    const from = Math.min(at, ta.value.length);
    const live = ta.selectionStart ?? from;
    const done = insertText(ta.value, from, text);
    write(ta, done.value, live >= from ? live + text.length : live);
    ta.focus();
  }

  function handleKey(e: KeyboardEvent): boolean {
    if (!open() || e.isComposing || MODIFIERS.has(e.key)) return false;
    const plain = !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey;
    const move = plain ? MOVES[e.key] : undefined;
    const owned = move !== undefined || (plain && (e.key === "Enter" || e.key === "Escape"));
    if (!owned) {
      // Any other key closes the picker and does what it always does,
      // so a typed letter is never lost to a popup the user forgot.
      close();
      return false;
    }
    e.preventDefault();
    // The `window` shortcut dispatcher must not also read an arrow or
    // Enter (see the Tab branch in `BlockEditor`).
    e.stopImmediatePropagation();
    if (move) setCursor((c) => stepSlug(c, move, deps.todaySlug() ?? c));
    else if (e.key === "Enter") void pick(cursor());
    else close();
    return true;
  }

  return { open, cursor, begin, handleKey, pick, close };
}
