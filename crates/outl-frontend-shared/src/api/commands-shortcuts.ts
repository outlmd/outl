/**
 * The shortcut catalog and what every client does with each action:
 * mirrors of `outl_shortcuts::{Mode, Key, Chord, Action, Binding}` and
 * of `outl_tauri_shared::commands::shortcuts::{SupportDto,
 * ActionSupportDto}`, plus the two commands that return them.
 *
 * Moved here from the desktop's `lib/api.ts` when the phone gained a `/`
 * menu: an action row is offered only where `listActionSupport` says the
 * client does it, so both clients read the same answer. Re-exported from
 * `commands.ts`, which stays the import path every client uses, and
 * listed in `ts_parser::MIRROR_FILES` so the pins can see it.
 *
 * Turning a `KeyboardEvent` into a {@link Chord} stays on the desktop,
 * with the `MOD_*` bitflags: keybindings do not enter this library.
 */
import { invoke } from "@tauri-apps/api/core";

export type ShortcutMode =
  | "global"
  | "normal"
  | "insert"
  | "visual"
  | "overlay";

/** Chord key — tagged union mirror of `outl_shortcuts::chord::Key`. */
export type Key =
  | { kind: "Char"; value: string }
  | { kind: "Enter" }
  | { kind: "Esc" }
  | { kind: "Tab" }
  | { kind: "Backspace" }
  | { kind: "Delete" }
  | { kind: "Up" }
  | { kind: "Down" }
  | { kind: "Left" }
  | { kind: "Right" }
  | { kind: "Home" }
  | { kind: "End" }
  | { kind: "PageUp" }
  | { kind: "PageDown" }
  | { kind: "Space" }
  | { kind: "Function"; value: number };

export interface Chord {
  /** Bitflags of `outl_shortcuts::chord::Modifiers` (the desktop's `MOD_*`). */
  mods: number;
  key: Key;
}

/** Action discriminant — string `kind` mirrors Rust `Action` variants. */
export type Action =
  | { kind: "OpenPicker" }
  | { kind: "OpenCommandPalette" }
  | { kind: "ToggleHelp" }
  | { kind: "ToggleSidebar" }
  | { kind: "CycleRegionFocus" }
  | { kind: "ToggleBacklinks" }
  | { kind: "ToggleUnlinkedReferences" }
  | { kind: "QuickCapture" }
  | { kind: "TogglePluginPageView" }
  | { kind: "ExportMarkdown" }
  | { kind: "ImportWorkspace" }
  | { kind: "ToggleFocusMode" }
  // The graph view (read-only, desktop-only today, no chord in v1).
  | { kind: "OpenGraphView" }
  | { kind: "OpenLocalGraph" }
  // Reminders (`remind::`) — authoring + the panel. Delivery is
  // per-OS and never a chord.
  | { kind: "InsertRemind" }
  | { kind: "InsertRemindNag" }
  | { kind: "OpenReminders" }
  | { kind: "OpenTaskList" }
  | { kind: "SnoozeReminder" }
  // Properties (`key:: value`) — the generic door `remind::` chords
  // are one special case of. `TogglePin` is TUI-only; it is listed so
  // the mirror of the Rust enum stays complete (the desktop fetches
  // the *whole* catalog and an unlisted `kind` is silent drift).
  | { kind: "AddProperty" }
  | { kind: "OpenProperties" }
  | { kind: "TogglePin" }
  | { kind: "OpenSettings" }
  | { kind: "Quit" }
  | { kind: "OpenToday" }
  | { kind: "OpenYesterday" }
  | { kind: "OpenTomorrow" }
  | { kind: "PrevDay" }
  | { kind: "NextDay" }
  | { kind: "NavigateBack" }
  | { kind: "NavigateForward" }
  | { kind: "SelectionDown" }
  | { kind: "SelectionUp" }
  | { kind: "OpenRefUnderCursor" }
  | { kind: "EnterInsert" }
  | { kind: "EnterInsertAtStart" }
  | { kind: "EnterInsertAfter" }
  | { kind: "EnterInsertAtEnd" }
  | { kind: "DeleteCharUnderCursor" }
  | { kind: "DeleteCharBeforeCursor" }
  | { kind: "DeleteToEndOfBlock" }
  | { kind: "ChangeToEndOfBlock" }
  | { kind: "SubstituteBlock" }
  | { kind: "SubstituteChar" }
  | { kind: "ReplaceChar" }
  | { kind: "FindCharForward" }
  | { kind: "FindCharBackward" }
  | { kind: "ToggleCharCase" }
  | { kind: "CursorWordEnd" }
  | { kind: "UnfoldAll" }
  | { kind: "FoldAll" }
  | { kind: "ZoomIn" }
  | { kind: "ZoomOut" }
  | { kind: "CenterViewport" }
  | { kind: "SearchWordForward" }
  | { kind: "SearchWordBackward" }
  | { kind: "FindInPage" }
  | { kind: "ReselectLastVisual" }
  | { kind: "IndentVisualRange" }
  | { kind: "OutdentVisualRange" }
  | { kind: "NewBlockBelow" }
  | { kind: "NewBlockAbove" }
  | { kind: "IndentBlock" }
  | { kind: "OutdentBlock" }
  | { kind: "MoveBlockUp" }
  | { kind: "MoveBlockDown" }
  | { kind: "DeleteBlock" }
  | { kind: "DeletePage" }
  | { kind: "OpenBacklinkContext" }
  | { kind: "OpenBlockRefs" }
  | { kind: "ToggleCollapsed" }
  | { kind: "ToggleTodo" }
  | { kind: "MarkDone" }
  | { kind: "CopyBlockRef" }
  | { kind: "CopyBlockEmbed" }
  | { kind: "CutBlock" }
  | { kind: "CopyBlock" }
  | { kind: "PasteBlock" }
  | { kind: "PasteClipboard" }
  | { kind: "ExitInsert" }
  | { kind: "CommitAndContinue" }
  | { kind: "DeleteEmptyBlock" }
  | { kind: "EnterVisual" }
  | { kind: "YankCurrentBlock" }
  | { kind: "YankRange" }
  | { kind: "DeleteRange" }
  | { kind: "SelectRangeDown" }
  | { kind: "SelectRangeUp" }
  | { kind: "SelectAllBlocks" }
  | { kind: "MoveVisualRangeUp" }
  | { kind: "MoveVisualRangeDown" }
  | { kind: "RunCodeBlock" }
  | { kind: "Undo" }
  | { kind: "Redo" }
  | { kind: "WrapBold" }
  | { kind: "WrapItalic" }
  | { kind: "WrapCode" }
  | { kind: "WrapStrike" }
  | { kind: "InsertLink" };

export interface Binding {
  /** `ChordSequence` — array of one (single chord) or two (vim-style `g j`). */
  chord: Chord[];
  mode: ShortcutMode;
  action: Action;
  description: string;
}

/**
 * Fetch the full binding catalog from the backend. Cached after the
 * first call (bindings never change at runtime today); a future
 * config-reload path can invalidate.
 */
export function listShortcutBindings(): Promise<Binding[]> {
  return invoke<Binding[]>("list_shortcut_bindings");
}

/**
 * What a client does with an action — the wire form of
 * `outl_shortcuts::Support`.
 *
 * `why` is the text shown to the *user*, not a log line. It is
 * `null` for `full` and `native`, which are the two states where
 * there is nothing to explain.
 */
export interface SupportDto {
  kind: "full" | "native" | "partial" | "missing" | "n/a";
  why: string | null;
}

/** Per-client support for one action in the catalog. */
export interface ActionSupport {
  action: Action;
  /**
   * What the user types to reach this action in the `/` menu.
   *
   * Comes from `outl_shortcuts::command_name`, never derived here:
   * this client used to kebab-case the variant locally, which is how
   * `/today` became `/open-today` on the desktop while the TUI kept
   * calling it `today`.
   */
  command: string;
  tui: SupportDto;
  desktop: SupportDto;
  mobile: SupportDto;
}

/**
 * Fetch what every client does with every action.
 *
 * The desktop uses its own column to tell the user why a chord did
 * nothing; the `/` menu offers an action row only where its client's
 * column says `full`.
 *
 * Single owner: `crates/outl-shortcuts/src/support.rs`. See
 * [`docs/client-parity.md`](../../../../docs/client-parity.md).
 */
export function listActionSupport(): Promise<ActionSupport[]> {
  return invoke<ActionSupport[]>("list_action_support");
}
