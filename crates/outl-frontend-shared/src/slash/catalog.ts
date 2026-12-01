/**
 * What the inline `/` menu lists, and in what order — for every GUI
 * client.
 *
 * Moved here from the desktop when the phone gained the same menu: two
 * clients deciding the universe on their own is how one comes to offer
 * a row the other cannot find. Each client keeps only what it cannot
 * share — the popup or chip strip, the keys, and the handler map that
 * runs an action row.
 *
 * Every row is a {@link PluginCommand}, so one popup renders plugin
 * commands and the core's own rows alike. A core row is tagged with a
 * reserved sentinel `plugin_id` that no loadable plugin directory can
 * claim, and the client's runner (`createNativeSlashOps`, plus its
 * action handler map) takes it before `pluginRun`.
 */
import type { InsertCommandDto } from "../api/commands";
import type { PluginCommand, TemplateDto } from "../api/types";
import type { PaletteActionRow } from "../palette";

/**
 * Reserved `plugin_id` for the native `/template <name>` slash entries.
 * Structural templates ship in the core (reachable via TUI/CLI/MCP), so
 * they appear in the slash menu WITHOUT a plugin. The runner intercepts
 * this id and calls `instantiateTemplateAt` instead of `pluginRun`.
 */
export const NATIVE_TEMPLATE_PLUGIN_ID = "@outl/template";

/**
 * Reserved `plugin_id` for the native `/upload` slash entry. File upload
 * is a core feature (also reachable via the toolbar, TUI `/upload`, and
 * drag-drop), so it appears in the slash menu WITHOUT a plugin. The
 * runner intercepts this id and opens the client's file picker.
 */
export const NATIVE_ASSET_PLUGIN_ID = "@outl/asset";

/**
 * The single native `/upload` row — opens the OS file picker and
 * attaches the chosen file's link. Kept as a one-element array so it
 * merges into the command list the same way
 * {@link templateSlashCommands} does.
 */
export function assetSlashCommands(): PluginCommand[] {
  return [
    {
      plugin_id: NATIVE_ASSET_PLUGIN_ID,
      command_id: "upload",
      title: "upload: attach a file",
    },
  ];
}

/**
 * Reserved `plugin_id` for a command that **acts on the block the slash
 * was typed in**, rather than inserting text or opening a picker.
 *
 * `/quote` is the one row today. It is not an `Action` and has no
 * chord; `Capability::BlockquoteToggle` is where the per-client verdict
 * is recorded instead.
 */
export const NATIVE_BLOCK_PLUGIN_ID = "@outl/block";

/**
 * The native `/quote` row — toggles the CommonMark `"> "` prefix on
 * the block the slash was typed in.
 *
 * The `title` says what the row does in both directions, because the
 * row is the only place a user meets the gesture — there is no chord
 * and no help-overlay entry to carry it.
 */
export function blockSlashCommands(): PluginCommand[] {
  return [
    {
      plugin_id: NATIVE_BLOCK_PLUGIN_ID,
      command_id: "quote",
      title: "quote: make this block a blockquote (or undo it)",
    },
  ];
}

/**
 * Project the workspace's structural templates onto synthetic
 * {@link PluginCommand} rows. `command_id` carries the template's
 * invocation name (what `instantiateTemplateAt` needs); `title` is a
 * friendly label. Empty when the workspace has no template.
 */
export function templateSlashCommands(templates: TemplateDto[]): PluginCommand[] {
  return templates.map((t) => ({
    plugin_id: NATIVE_TEMPLATE_PLUGIN_ID,
    command_id: t.name,
    title: `template: ${t.name}${t.duplicate ? " (duplicate name)" : ""}`,
  }));
}

/**
 * Reserved `plugin_id` for the client's **own** commands — the actions
 * it already dispatches from a chord, a palette or a button.
 *
 * The **name** on each row comes from `outl_shortcuts::command_name`,
 * never from a derivation here: see {@link actionSlashCommands}.
 */
export const NATIVE_ACTION_PLUGIN_ID = "@outl/action";

/**
 * Reserved `plugin_id` for a command that writes **text at the caret**
 * rather than acting — `/date-today`, `/time-now`, `/week-num`, and
 * `/date` once its day is picked.
 *
 * `outl_actions::insert` is the catalog, shared with the TUI, so
 * `/date-today` produces the same `[[YYYY-MM-DD]]` in a terminal and in
 * a webview, and no client holds a date format of its own. The client
 * runs this row through `resolveInsertCommand` and splices the reply
 * over the `/token`.
 */
export const NATIVE_INSERT_PLUGIN_ID = "@outl/insert";

/** What a client can collect for an insert command that needs an argument. */
export interface InsertSlashOptions {
  /**
   * `true` when the client opens a date picker for a `picks_date` row.
   * Defaults to `false`, so a client that has not wired one never shows
   * a row that can only fail.
   */
  datePicker?: boolean;
}

/**
 * Project the text-inserting commands onto slash-menu rows.
 *
 * A command needing an argument is listed only when the client can
 * collect it: the `/` trigger closes on the first space
 * (`detectSlashContext`), so `/date +3d` cannot be typed here. A
 * `picks_date` row is collected by the client's date picker; a typed
 * offset stays a TUI `:` palette affair.
 */
export function insertSlashCommands(
  commands: InsertCommandDto[],
  opts: InsertSlashOptions = {},
): PluginCommand[] {
  return commands
    .filter((c) => !c.needs_args || (opts.datePicker === true && c.picks_date))
    .map((c) => ({
      plugin_id: NATIVE_INSERT_PLUGIN_ID,
      command_id: c.name,
      title: c.description,
    }));
}

/**
 * Whether accepting `cmd` should open the date picker rather than
 * resolve right away.
 *
 * The answer is the catalog's `picks_date`, looked up by the row's
 * name; no client compares against the string `"date"`. `PluginCommand`
 * is not widened to carry the flag, because it is a pinned wire shape
 * (`wire_plugins.rs`) and this is not a fact a plugin can state.
 */
export function isDatePickRow(cmd: PluginCommand, inserts: InsertCommandDto[]): boolean {
  return (
    cmd.plugin_id === NATIVE_INSERT_PLUGIN_ID &&
    inserts.some((c) => c.picks_date && c.name === cmd.command_id)
  );
}

/**
 * Project the client's own actions onto slash-menu rows.
 *
 * Two facts, neither decided here:
 *
 * - **Which actions** is the client's answer — the ones it has a
 *   handler for, labelled with the catalog's own description. A second
 *   filter here would be a second opinion about what the client can do
 *   (invariant 12).
 * - **What the user types** is `name`, resolved by the caller from
 *   `outl_shortcuts::command_name`.
 *
 * The desktop used to kebab-case the variant locally (`OpenToday` →
 * `open-today`) while the TUI carried its own literal (`today`), so a
 * user who learned `/today` in the terminal found a row with another
 * name on it. `PaletteActionRow<unknown>` so a client with chords and
 * one without pass the same rows.
 */
export function actionSlashCommands(
  rows: (PaletteActionRow<unknown> & { name: string })[],
): PluginCommand[] {
  return rows.map((r) => ({
    plugin_id: NATIVE_ACTION_PLUGIN_ID,
    command_id: r.name,
    title: r.label,
  }));
}

/** Everything one `/` menu lists, before ranking. */
export interface SlashUniverseInput {
  inserts: InsertCommandDto[];
  templates: TemplateDto[];
  plugins: PluginCommand[];
  /** The client's action rows, already projected by {@link actionSlashCommands}. */
  actions: PluginCommand[];
  /** See {@link InsertSlashOptions.datePicker}. */
  datePicker?: boolean;
}

/**
 * The whole menu, in the order a bare `/` lists it: `/upload`,
 * `/quote`, the inserts, the templates, the plugins, then the client's
 * actions. Ranking is stable, so this order is also the tiebreak
 * between two rows {@link rankSlashCommands} scores the same.
 */
export function buildSlashUniverse(input: SlashUniverseInput): PluginCommand[] {
  return [
    ...assetSlashCommands(),
    ...blockSlashCommands(),
    ...insertSlashCommands(input.inserts, { datePicker: input.datePicker }),
    ...templateSlashCommands(input.templates),
    ...input.plugins,
    ...input.actions,
  ];
}

/**
 * Rank slash commands against a query.
 *
 * Matching is keyed on the command **id** first (what the user types —
 * `/stats` — mirroring the TUI / CLI), then the human title. Ordering:
 *
 * 1. id equals the query        (`/date` → `date`, ahead of `date-today`)
 * 2. id starts with the query   (`/sta` → `stats`)
 * 3. id contains the query
 * 4. title contains the query
 *
 * An empty query returns every command (the bare `/` "show all" case).
 * Commands matching nothing are dropped. Ties keep input order (stable
 * sort).
 */
export function rankSlashCommands(all: PluginCommand[], query: string): PluginCommand[] {
  const q = query.toLowerCase();
  return all
    .map((c, i) => {
      const id = c.command_id.toLowerCase();
      const title = c.title.toLowerCase();
      let score = -1;
      if (q === "") score = 0;
      else if (id === q) score = 4;
      else if (id.startsWith(q)) score = 3;
      else if (id.includes(q)) score = 2;
      else if (title.includes(q)) score = 1;
      return { c, score, i };
    })
    .filter((r) => r.score >= 0)
    .sort((a, b) => b.score - a.score || a.i - b.i)
    .map((r) => r.c);
}
