import { describe, expect, it } from "vitest";

import type { InsertCommandDto } from "../api/commands";
import type { PluginCommand, TemplateDto } from "../api/types";
import type { PaletteActionRow } from "../palette";
import {
  NATIVE_ACTION_PLUGIN_ID,
  NATIVE_ASSET_PLUGIN_ID,
  NATIVE_BLOCK_PLUGIN_ID,
  NATIVE_INSERT_PLUGIN_ID,
  NATIVE_TEMPLATE_PLUGIN_ID,
  actionSlashCommands,
  blockSlashCommands,
  buildSlashUniverse,
  insertSlashCommands,
  isDatePickRow,
  rankSlashCommands,
} from "./catalog";

const cmd = (command_id: string, title: string): PluginCommand => ({
  plugin_id: `app.outl.examples.${command_id}`,
  command_id,
  title,
});

const ALL: PluginCommand[] = [
  cmd("stats", "Workspace statistics"),
  cmd("greet", "Greet me"),
  cmd("pick", "Pick a random task"),
  cmd("todo-archive-done", "Archive DONE blocks"),
];

describe("rankSlashCommands", () => {
  it("ranks the id-prefix match on top — the `/sta` report", () => {
    const out = rankSlashCommands(ALL, "sta");
    expect(out[0].command_id).toBe("stats");
  });

  it("matches by full id and keeps it first", () => {
    const out = rankSlashCommands(ALL, "stats");
    expect(out[0].command_id).toBe("stats");
  });

  it("returns every command for an empty query (bare `/`)", () => {
    expect(rankSlashCommands(ALL, "")).toHaveLength(ALL.length);
  });

  it("falls back to a title match when the id does not match", () => {
    // No id contains "archive"; only the title "Archive DONE blocks".
    const out = rankSlashCommands(ALL, "archive");
    expect(out.map((c) => c.command_id)).toContain("todo-archive-done");
  });

  it("drops commands that match neither id nor title", () => {
    expect(rankSlashCommands(ALL, "zzzz")).toEqual([]);
  });

  it("ranks id-substring above title-substring", () => {
    // Query "e": id "greet" (substring) must outrank a title-only hit.
    const out = rankSlashCommands(ALL, "gree");
    expect(out[0].command_id).toBe("greet");
  });

  it("the exact name beats every prefix match", () => {
    // `/date` sits after `/date-today` in the catalog, and both start
    // with "date"; without its own tier the exact row came second, so
    // Enter on `/date` ran `/date-today`.
    const out = rankSlashCommands(
      [cmd("date-today", "Insert today"), cmd("dates", "x"), cmd("date", "Pick a day")],
      "date",
    );
    expect(out.map((c) => c.command_id)).toEqual(["date", "date-today", "dates"]);
  });

  it("matches the exact name regardless of case", () => {
    const out = rankSlashCommands([cmd("date-today", "x"), cmd("date", "y")], "DATE");
    expect(out[0].command_id).toBe("date");
  });
});

const insert = (
  name: string,
  needs_args: boolean,
  picks_date: boolean,
): InsertCommandDto => ({
  name,
  description: `${name}: does a thing`,
  aliases: [],
  needs_args,
  picks_date,
});

const INSERTS: InsertCommandDto[] = [
  insert("date-today", false, false),
  insert("time-now", false, false),
  insert("date", true, true),
];

describe("insertSlashCommands", () => {
  it("leaves the picker row out unless the client has a picker", () => {
    // A client that has not wired the picker yet must not show a row
    // that can only fail: the `/` trigger closes on the first space,
    // so the argument is unreachable from the menu.
    const ids = insertSlashCommands(INSERTS).map((c) => c.command_id);
    expect(ids).toEqual(["date-today", "time-now"]);
  });

  it("offers the picker row when the client says it has one", () => {
    const rows = insertSlashCommands(INSERTS, { datePicker: true });
    expect(rows.map((c) => c.command_id)).toEqual(["date-today", "time-now", "date"]);
    expect(rows.every((r) => r.plugin_id === NATIVE_INSERT_PLUGIN_ID)).toBe(true);
  });

  it("still leaves out an argument the picker cannot collect", () => {
    const rows = insertSlashCommands([insert("repeat", true, false)], {
      datePicker: true,
    });
    expect(rows).toEqual([]);
  });
});

describe("isDatePickRow", () => {
  const [, , date] = insertSlashCommands(INSERTS, { datePicker: true });

  it("is true for the row the catalog says picks a date", () => {
    expect(isDatePickRow(date, INSERTS)).toBe(true);
  });

  it("is false for a plain insert", () => {
    const [today] = insertSlashCommands(INSERTS);
    expect(isDatePickRow(today, INSERTS)).toBe(false);
  });

  it("asks the catalog, not the name", () => {
    // A plugin may well name a command `date`; only the insert
    // sentinel's row, flagged by the catalog, opens the picker.
    expect(isDatePickRow({ ...date, plugin_id: "@acme/cal" }, INSERTS)).toBe(false);
    const renamed = INSERTS.map((c) => ({ ...c, picks_date: false }));
    expect(isDatePickRow(date, renamed)).toBe(false);
  });
});

describe("buildSlashUniverse", () => {
  const templates: TemplateDto[] = [
    { name: "meeting", slug: "templates-meeting", duplicate: false },
  ];
  const plugin = cmd("stats", "Workspace statistics");
  const action: PluginCommand = {
    plugin_id: NATIVE_ACTION_PLUGIN_ID,
    command_id: "today",
    title: "Open today's journal",
  };

  it("lists every contributor in the menu's order", () => {
    const all = buildSlashUniverse({
      inserts: INSERTS,
      templates,
      plugins: [plugin],
      actions: [action],
      datePicker: true,
    });
    expect(all.map((c) => [c.plugin_id, c.command_id])).toEqual([
      [NATIVE_ASSET_PLUGIN_ID, "upload"],
      [NATIVE_BLOCK_PLUGIN_ID, "quote"],
      [NATIVE_INSERT_PLUGIN_ID, "date-today"],
      [NATIVE_INSERT_PLUGIN_ID, "time-now"],
      [NATIVE_INSERT_PLUGIN_ID, "date"],
      [NATIVE_TEMPLATE_PLUGIN_ID, "meeting"],
      [plugin.plugin_id, "stats"],
      [NATIVE_ACTION_PLUGIN_ID, "today"],
    ]);
  });

  it("passes the picker flag through to the inserts", () => {
    const all = buildSlashUniverse({
      inserts: INSERTS,
      templates: [],
      plugins: [],
      actions: [],
    });
    expect(all.some((c) => c.command_id === "date")).toBe(false);
  });
});

/**
 * The slash menu's universe used to be `upload` + templates + plugins,
 * so on a workspace with neither it listed exactly one row while the
 * TUI's `/` listed 31. These pin the native half: the actions this
 * client already dispatches from the keyboard and the palette.
 */
describe("actionSlashCommands", () => {
  // `name` is what `outl_shortcuts::command_name` answered — the
  // same string the TUI's own built-ins read their names from. The
  // caller resolves it; nothing here derives one.
  const row = (
    action: string,
    name: string,
    label: string,
  ): PaletteActionRow<unknown> & { name: string } => ({
    kind: "action",
    action,
    label,
    chord: null,
    name,
  });

  it("lists one row per action, named by the catalog", () => {
    const out = actionSlashCommands([
      row("OpenToday", "today", "Open today's journal"),
      row("ToggleSidebar", "toggle-sidebar", "Toggle the sidebar"),
    ]);
    expect(out).toEqual([
      {
        plugin_id: NATIVE_ACTION_PLUGIN_ID,
        command_id: "today",
        title: "Open today's journal",
      },
      {
        plugin_id: NATIVE_ACTION_PLUGIN_ID,
        command_id: "toggle-sidebar",
        title: "Toggle the sidebar",
      },
    ]);
  });

  it("calls it what the TUI calls it", () => {
    // The reason `command_name` exists. This client used to derive
    // the name from the variant and list `/open-today`, so a user who
    // learned `/today` in the terminal found a row with another name
    // on it. Nothing here may re-derive it.
    const out = rankSlashCommands(
      actionSlashCommands([row("OpenToday", "today", "Open today's journal")]),
      "today",
    );
    expect(out.map((c) => c.command_id)).toEqual(["today"]);
  });
});

describe("blockSlashCommands", () => {
  it("offers /quote under the block sentinel", () => {
    // The desktop's only route to `toggle_quote`. Before this row the
    // command was registered on both GUI clients, documented in two
    // places as in use, and called by nothing — so the row *existing*
    // is the assertion, not its label.
    expect(blockSlashCommands()).toEqual([
      {
        plugin_id: NATIVE_BLOCK_PLUGIN_ID,
        command_id: "quote",
        title: "quote: make this block a blockquote (or undo it)",
      },
    ]);
  });

  it("is found by the name a user types", () => {
    const out = rankSlashCommands([...ALL, ...blockSlashCommands()], "quo");
    expect(out[0].command_id).toBe("quote");
  });

  it("does not shadow a plugin's own id", () => {
    // The sentinel is not a loadable plugin directory, so a real
    // plugin can never claim it — but two rows answering `/quote`
    // would still be two things one key means.
    const ids = [...ALL, ...blockSlashCommands()].map((c) => c.command_id);
    expect(new Set(ids).size).toBe(ids.length);
  });
});
