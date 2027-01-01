import { parseItemId, recordToStore } from "@outl/shared/toolbar";

/**
 * What a toolbar button does, supplied by `Journal`.
 *
 * Every handler that needs the block being edited takes it as an
 * argument rather than reading a signal, so this module holds no view
 * state and can be driven straight from a test.
 */
export interface ToolbarHandlers {
  /** The block currently in edit mode, or `null`. */
  editingId: () => string | null;
  indent: (id: string) => void;
  outdent: (id: string) => void;
  moveUp: (id: string) => void;
  moveDown: (id: string) => void;
  undo: () => void;
  redo: () => void;
  toggleTodo: (id: string) => void;
  delete: (id: string) => void;
  createAfter: (id: string) => void;
  appendBlock: () => void;
  wrapSelection: (kind: "bold" | "italic" | "code") => void;
  insertPair: (open: string, close: string) => void;
  insertText: (text: string) => void;
  commitEdit: () => void;
  /** Code and table edits act on the focused textarea's caret. */
  codeIndent: () => void;
  codeOutdent: () => void;
  exitFence: () => void;
  tableNextCell: () => void;
  tableNewRow: () => void;
  tableNewCol: () => void;
  /** An app command the user put on the bar (`cmd:<action>`). */
  runCommand: (action: string) => void;
  runPlugin: (pluginId: string, commandId: string) => void;
  /**
   * Drop focus from whatever field holds it. For a field the page's
   * `editingId` does not track (a backlink row's own editor), where
   * blur is the commit point and the only way the keyboard goes down.
   */
  dismissKeyboard: () => void;
}

/**
 * Single dispatch for a toolbar action, shared by the two surfaces that
 * fire them: the iOS native bar (via `window.__outlToolbar`) and the web
 * `<KeyboardAccessory />` (Android). One switch means the two bars can't
 * drift on what a button does.
 *
 * It is also the single place a tap is **counted**. The counts feed the
 * MFU order *and* the settings sheet's Lock / Reset, and that sheet is
 * web on both platforms — so counting inside the native bar (which is
 * what Swift's `ToolbarMFU.record` used to do, into `UserDefaults`) left
 * the sheet reading an always-empty store: "Lock button order" froze a
 * cold-start row instead of the user's, and "Reset button order" did
 * nothing. Counting here puts it on the path both bars already share.
 * Full reasoning: `docs/mobile-ux.md` → Keyboard accessory bar.
 *
 * `action` arrives as a bare string because the iOS bridge sends one:
 * a builtin, `cmd:<action>` or `plugin:<id>:<command>`. Only builtins
 * are recorded, or anything else would sit in the counts store forever.
 */
export function dispatchToolbarAction(
  action: string,
  h: ToolbarHandlers,
): void {
  const item = parseItemId(action);
  if (!item) return;
  if (item.kind === "command") return h.runCommand(item.action);
  if (item.kind === "plugin") return h.runPlugin(item.pluginId, item.commandId);
  recordToStore(item.action);
  const id = h.editingId();
  switch (item.action) {
    case "indent":
      if (id) h.indent(id);
      return;
    case "outdent":
      if (id) h.outdent(id);
      return;
    case "moveUp":
      if (id) h.moveUp(id);
      return;
    case "moveDown":
      if (id) h.moveDown(id);
      return;
    case "undo":
      h.undo();
      return;
    case "redo":
      h.redo();
      return;
    case "todo":
      if (id) h.toggleTodo(id);
      return;
    case "delete":
      if (id) h.delete(id);
      return;
    case "newLine":
      if (id) h.createAfter(id);
      else h.appendBlock();
      return;
    case "bold":
    case "italic":
    case "code":
      h.wrapSelection(item.action);
      return;
    case "insertRef":
      h.insertPair("[[", "]]");
      return;
    case "insertBlock":
      h.insertPair("((", "))");
      return;
    case "insertHash":
      h.insertText("#");
      return;
    case "done":
      if (id) h.commitEdit();
      else h.dismissKeyboard();
      return;
    case "codeIndent":
    case "codeOutdent":
    case "exitFence":
    case "tableNextCell":
    case "tableNewRow":
    case "tableNewCol":
      if (id) h[item.action]();
      return;
  }
}
