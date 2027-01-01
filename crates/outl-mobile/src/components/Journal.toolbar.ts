/**
 * The keyboard toolbar's editor side: what each button does to the
 * focused textarea, which row the caret calls for, and the bridge to
 * the native iOS bar.
 */
import { createEffect, createSignal, on, onCleanup, type Accessor } from "solid-js";
import type { PluginRunReply } from "@outl/shared/api/types";
import { pluginRun } from "@outl/shared/api/commands";
import {
  resolveToolbarContext,
  type ToolbarCommandDescriptor,
  type ToolbarContext,
} from "@outl/shared/toolbar";

import {
  closeFence,
  indentCodeLine,
  outdentCodeLine,
  type TextEdit,
} from "../lib/fence-edit";
import { haptic } from "../lib/haptics";
import type { MobileAction } from "../lib/palette-actions";
import { applyPluginReply, pluginFlight, type PluginReplySink } from "../lib/plugin-reply";
import { newColumn, newRow, nextCell } from "../lib/table-edit";
import { parkCaret, spliceText } from "../lib/textarea";
import { loadToolbarCommands } from "../lib/toolbar-commands";
import { commitLocked } from "./Journal.slash";
import { dispatchToolbarAction, type ToolbarHandlers } from "./Journal.toolbar-dispatch";

type BlockHandlers = Pick<
  ToolbarHandlers,
  | "editingId"
  | "indent"
  | "outdent"
  | "moveUp"
  | "moveDown"
  | "undo"
  | "redo"
  | "toggleTodo"
  | "delete"
  | "appendBlock"
>;

export interface JournalToolbarDeps extends BlockHandlers {
  createAfter: (id: string) => unknown;
  commitEdit: () => Promise<boolean>;
  activeTextarea: Accessor<HTMLTextAreaElement | null>;
  draft: Accessor<string>;
  setDraft: (text: string) => void;
  paletteHandlers: () => Record<MobileAction, () => void>;
  pageId: () => string | null;
  pluginSink: PluginReplySink;
  pluginsOpen: Accessor<boolean>;
  setError: (message: string) => void;
}

export interface ToolbarState {
  context: ToolbarContext;
  /** `null` until the plugin list loaded. */
  commands: { id: string; label: string }[] | null;
}

const CARET_EVENTS = ["focus", "input", "click", "keyup", "select"] as const;

export function createJournalToolbar(deps: JournalToolbarDeps) {
  const [context, setContext] = createSignal<ToolbarContext>("text");
  const [commands, setCommands] = createSignal<ToolbarCommandDescriptor[] | null>(null);

  /** The textarea of the block being edited, if it is still on screen. */
  function editor(): HTMLTextAreaElement | null {
    const el = deps.activeTextarea();
    return deps.editingId() && el?.isConnected ? el : null;
  }

  function refreshContext() {
    const el = editor();
    setContext(
      el ? resolveToolbarContext(el.value, el.selectionStart ?? el.value.length) : "text",
    );
  }

  createEffect(() => {
    const el = deps.activeTextarea();
    if (!el) return;
    // `selectionchange` fires on the document, for any field.
    const onSelection = () => {
      if (document.activeElement === el) refreshContext();
    };
    for (const name of CARET_EVENTS) el.addEventListener(name, refreshContext);
    document.addEventListener("selectionchange", onSelection);
    onCleanup(() => {
      for (const name of CARET_EVENTS) el.removeEventListener(name, refreshContext);
      document.removeEventListener("selectionchange", onSelection);
    });
  });

  // Draft changes made in code fire no event. The microtask lets
  // `parkCaret` place the caret before it is read.
  createEffect(() => {
    deps.draft();
    deps.editingId();
    deps.activeTextarea();
    queueMicrotask(refreshContext);
  });

  createEffect(() => {
    (window as unknown as { __outlToolbarState?: ToolbarState }).__outlToolbarState = {
      context: context(),
      commands: commands()?.map(({ id, label }) => ({ id, label })) ?? null,
    };
  });

  let loads = 0;
  /** A failed load keeps the last list; a late one never wins. */
  async function loadCommands() {
    const load = ++loads;
    try {
      const list = await loadToolbarCommands();
      if (load === loads) setCommands(list);
    } catch {
      // Plugins must never break editing.
    }
  }

  // A plugin installed or removed in the sheet changes the list.
  createEffect(
    on(deps.pluginsOpen, (open, wasOpen) => {
      if (wasOpen && !open) void loadCommands();
    }),
  );

  /** Splice and park around `setDraft` (`lib/textarea.ts`). */
  function place(el: HTMLTextAreaElement, caret: number) {
    parkCaret(el, caret);
    deps.setDraft(el.value);
    parkCaret(el, caret);
  }

  /**
   * Insert a snippet (or open/close pair) into the active textarea
   * synchronously so iOS keeps the keyboard up across the change.
   */
  function insertAtCursor(open: string, close: string = "") {
    const el = deps.activeTextarea();
    if (!el) return;
    const start = el.selectionStart ?? el.value.length;
    const end = el.selectionEnd ?? el.value.length;
    spliceText(el, start, end, open + close);
    place(el, start + open.length);
  }

  function wrapSelection(style: "bold" | "italic" | "code") {
    const el = deps.activeTextarea();
    if (!el) return;
    const start = el.selectionStart ?? el.value.length;
    const end = el.selectionEnd ?? el.value.length;
    const wrap = style === "bold" ? "**" : style === "italic" ? "*" : "`";
    const insert = `${wrap}${el.value.slice(start, end)}${wrap}`;
    spliceText(el, start, end, insert);
    place(el, start + insert.length);
  }

  /** Apply a code or table edit; `false` when it had nothing to do. */
  function edit(change: (text: string, caret: number) => TextEdit | null): boolean {
    const el = editor();
    if (!el) return false;
    const next = change(el.value, el.selectionStart ?? el.value.length);
    if (!next) return false;
    if (next.text === el.value) {
      parkCaret(el, next.caret);
    } else {
      spliceText(el, 0, el.value.length, next.text);
      place(el, next.caret);
    }
    refreshContext();
    return true;
  }

  /** `createAfter` splits at the caret, which `edit` left at the end. */
  function exitFence() {
    const id = deps.editingId();
    if (id && edit(closeFence)) deps.createAfter(id);
  }

  /** A command leaves the editor, so the edit is saved first. */
  async function afterCommit(run: () => unknown) {
    const el = editor();
    if (el) {
      if (!(await commitLocked(el, deps.commitEdit))) return;
    } else if (deps.editingId() && !(await deps.commitEdit())) return;
    await run();
  }

  function runCommand(action: string) {
    const handlers = deps.paletteHandlers();
    if (!Object.prototype.hasOwnProperty.call(handlers, action)) return;
    void afterCommit(handlers[action as MobileAction]);
  }

  function runPlugin(pluginId: string, commandId: string) {
    haptic("light");
    void afterCommit(async () => {
      try {
        const reply = await pluginFlight.run<PluginRunReply>(`${pluginId}:${commandId}`, () =>
          pluginRun(pluginId, commandId, deps.pageId()),
        );
        if (reply) applyPluginReply(reply, deps.pluginSink);
      } catch (e) {
        deps.setError(e instanceof Error ? e.message : String(e));
      }
    });
  }

  const handlers: ToolbarHandlers = {
    editingId: deps.editingId,
    indent: deps.indent,
    outdent: deps.outdent,
    moveUp: deps.moveUp,
    moveDown: deps.moveDown,
    undo: deps.undo,
    redo: deps.redo,
    toggleTodo: deps.toggleTodo,
    delete: deps.delete,
    createAfter: (id) => void deps.createAfter(id),
    appendBlock: deps.appendBlock,
    wrapSelection,
    insertPair: insertAtCursor,
    insertText: (text) => insertAtCursor(text),
    commitEdit: () => void deps.commitEdit(),
    dismissKeyboard: () => (document.activeElement as HTMLElement | null)?.blur(),
    codeIndent: () => void edit(indentCodeLine),
    codeOutdent: () => void edit(outdentCodeLine),
    exitFence,
    tableNextCell: () => void edit(nextCell),
    tableNewRow: () => void edit(newRow),
    tableNewCol: () => void edit(newColumn),
    runCommand,
    runPlugin,
  };

  /** Fired by both bars: the web one and, through
   *  `window.__outlToolbar`, the native one (`OutlToolbar.swift`). */
  const dispatch = (action: string) => dispatchToolbarAction(action, handlers);
  (window as unknown as { __outlToolbar?: (action: string) => void }).__outlToolbar = dispatch;

  return { dispatch, context, commands, loadCommands };
}
