/**
 * The phone's own commands as rows of the inline `/` menu: what each
 * one runs, and which ones are listed.
 *
 * A row is listed when `listActionSupport()` says the phone does the
 * action (`mobile: full`) **and** a handler below exists for it — the
 * desktop's rule (`lib/shortcuts.ts` → `publishSlashActions`), so the
 * two clients cannot disagree about what a row means. The name the
 * user types is the catalog's `ActionSupport.command`
 * (`outl_shortcuts::command_name`), never derived here.
 *
 * Every handler takes the id of the block the `/` was typed in, which
 * the caller captured before it committed the block: by the time a
 * handler runs there is no block in Insert to ask.
 *
 * Deliberately absent: what only means something from outside a block
 * or with a hardware keyboard (`EnterInsert*`, `ExitInsert`, `Yank*`,
 * `SelectRange*`, `OpenPicker`, `OpenCommandPalette`), and the creates
 * (`NewBlockAbove` / `NewBlockBelow`), whose new textarea would mount
 * two awaits after the tap, too late to raise the keyboard
 * (`lib/keyboard-keeper.ts`). `Journal.slash-actions.test.ts` holds
 * every key here to the catalog's mobile column.
 */
import type { Action, ActionSupport } from "@outl/shared/api/commands";
import type { PageView, PluginCommand } from "@outl/shared/api/types";
import { findBlock } from "@outl/shared/outline";
import { actionSlashCommands } from "@outl/shared/slash";

import type { MobileAction } from "../lib/palette-actions";

/** What runs a native action row, keyed by `Action` kind. */
export type SlashActionHandlers = Partial<Record<Action["kind"], (id: string) => void>>;

type BlockHandler = (id: string) => unknown;

export interface SlashActionDeps {
  /** The palette's handlers, so a row and a palette entry run one function. */
  palette: () => Record<MobileAction, () => void>;
  dayNav: { prevDay: () => unknown; nextDay: () => unknown };
  nav: { back: () => unknown; forward: () => unknown };
  blockOps: Record<
    | "indent"
    | "outdent"
    | "moveUp"
    | "moveDown"
    | "requestDelete"
    | "toggleTodo"
    | "copyBlockRef"
    | "copyBlockEmbed"
    | "copyBlock"
    | "pasteBlock",
    BlockHandler
  >;
  view: () => PageView | null;
  toggleCollapse: (id: string, next: boolean) => unknown;
  zoomIn: (id: string) => void;
  zoomOut: () => void;
  undo: () => unknown;
  redo: () => unknown;
  runCode: BlockHandler;
  openProperties: (id: string) => void;
  remind: BlockHandler;
}

export function buildSlashActionHandlers(d: SlashActionDeps): SlashActionHandlers {
  const pal = (a: MobileAction) => () => d.palette()[a]();
  const block = (f: BlockHandler) => (id: string) => void f(id);
  const run = (f: () => unknown) => () => void f();
  return {
    OpenToday: pal("OpenToday"),
    OpenYesterday: pal("OpenYesterday"),
    OpenTomorrow: pal("OpenTomorrow"),
    QuickCapture: pal("QuickCapture"),
    OpenTaskList: pal("TaskList"),
    OpenReminders: pal("OpenReminders"),
    OpenSettings: pal("OpenSettings"),
    FoldAll: pal("FoldAll"),
    UnfoldAll: pal("UnfoldAll"),
    PrevDay: run(d.dayNav.prevDay),
    NextDay: run(d.dayNav.nextDay),
    NavigateBack: run(d.nav.back),
    NavigateForward: run(d.nav.forward),
    Undo: run(d.undo),
    Redo: run(d.redo),
    ZoomIn: (id) => d.zoomIn(id),
    ZoomOut: () => d.zoomOut(),
    IndentBlock: block(d.blockOps.indent),
    OutdentBlock: block(d.blockOps.outdent),
    MoveBlockUp: block(d.blockOps.moveUp),
    MoveBlockDown: block(d.blockOps.moveDown),
    DeleteBlock: block(d.blockOps.requestDelete),
    ToggleTodo: block(d.blockOps.toggleTodo),
    CopyBlockRef: block(d.blockOps.copyBlockRef),
    CopyBlockEmbed: block(d.blockOps.copyBlockEmbed),
    CopyBlock: block(d.blockOps.copyBlock),
    PasteBlock: block(d.blockOps.pasteBlock),
    RunCodeBlock: block(d.runCode),
    OpenProperties: (id) => d.openProperties(id),
    InsertRemind: block(d.remind),
    ToggleCollapsed: (id) => {
      const node = findBlock(d.view()?.outline ?? [], id);
      if (node) void d.toggleCollapse(id, !node.collapsed);
    },
  };
}

/** The listed rows, and which action each typed name runs. */
export interface SlashActionRows {
  commands: PluginCommand[];
  kinds: Map<string, Action["kind"]>;
}

export function slashActionRows(
  support: ActionSupport[],
  handlers: SlashActionHandlers,
): SlashActionRows {
  const named = support
    .filter((r) => r.mobile.kind === "full" && handlers[r.action.kind] !== undefined)
    .map((r) => ({
      kind: "action" as const,
      action: r.action.kind,
      // The chip shows `/name`, so the name is the label too.
      label: r.command,
      chord: null,
      name: r.command,
    }));
  return {
    commands: actionSlashCommands(named),
    kinds: new Map(named.map((r) => [r.name, r.action])),
  };
}
