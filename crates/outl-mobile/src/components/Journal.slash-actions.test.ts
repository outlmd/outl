import { readFileSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it, vi } from "vitest";

import type { ActionSupport, SupportDto } from "@outl/shared/api/commands";
import { NATIVE_ACTION_PLUGIN_ID } from "@outl/shared/slash";

import {
  type SlashActionDeps,
  buildSlashActionHandlers,
  slashActionRows,
} from "./Journal.slash-actions";

/**
 * The phone's own commands in the `/` menu. Two rules, both about not
 * offering a row that lies:
 *
 * - a row exists only where the catalog says the phone does the action
 *   (`mobile: full`) **and** this file has a handler for it, the same
 *   rule as the desktop;
 * - every handler here is for an action the catalog already calls
 *   `full` on mobile, so adding one cannot quietly widen what the phone
 *   claims (invariant 12) without `support.rs` saying so first.
 */

function deps(): SlashActionDeps {
  const fn = () => vi.fn();
  return {
    palette: () => ({
      OpenToday: fn(),
      OpenYesterday: fn(),
      OpenTomorrow: fn(),
      QuickCapture: fn(),
      TaskList: fn(),
      OpenTrash: fn(),
      OpenReminders: fn(),
      OpenCalendar: fn(),
      SyncNow: fn(),
      OpenDevices: fn(),
      OpenPlugins: fn(),
      OpenSettings: fn(),
      FoldAll: fn(),
      UnfoldAll: fn(),
    }),
    dayNav: { prevDay: fn(), nextDay: fn() },
    nav: { back: fn(), forward: fn() },
    blockOps: {
      indent: fn(),
      outdent: fn(),
      moveUp: fn(),
      moveDown: fn(),
      requestDelete: fn(),
      toggleTodo: fn(),
      copyBlockRef: fn(),
      copyBlockEmbed: fn(),
      copyBlock: fn(),
      pasteBlock: fn(),
    },
    view: () => ({
      outline: [{ id: "b1", collapsed: true, children: [] }],
    }) as never,
    toggleCollapse: fn(),
    zoomIn: fn(),
    zoomOut: fn(),
    undo: fn(),
    redo: fn(),
    runCode: fn(),
    openProperties: fn(),
    remind: fn(),
  };
}

/** `Action` kinds the generated parity table marks plain ✅ on mobile. */
function mobileFull(): Set<string> {
  const doc = readFileSync(
    join(import.meta.dirname, "../../../../docs/client-parity.md"),
    "utf8",
  );
  // The Action table only: the capability table below it reuses some
  // names (`QuickCapture`) for a different question.
  const start = doc.indexOf("| Action | TUI | Desktop | Mobile |");
  const table = doc.slice(start, doc.indexOf("\n\n", start));
  const out = new Set<string>();
  for (const line of table.split("\n")) {
    const m = /^\| `(\w+)` \| [^|]* \| [^|]* \| (.*) \|$/.exec(line);
    if (m && m[2].trim() === "✅") out.add(m[1]);
  }
  return out;
}

const full: SupportDto = { kind: "full", why: null };
const missing: SupportDto = { kind: "missing", why: "not on the phone" };

function support(
  kind: string,
  command: string,
  mobile: SupportDto = full,
): ActionSupport {
  return {
    action: { kind } as ActionSupport["action"],
    command,
    tui: full,
    desktop: full,
    mobile,
  };
}

describe("buildSlashActionHandlers", () => {
  it("handles only actions the catalog calls full on the phone", () => {
    const allowed = mobileFull();
    expect(allowed.size).toBeGreaterThan(10);
    // The parse reads the mobile column, not the desktop one.
    expect(allowed.has("IndentBlock")).toBe(true);
    expect(allowed.has("MarkDone")).toBe(false);
    const handled = Object.keys(buildSlashActionHandlers(deps()));
    expect(handled.length).toBeGreaterThan(10);
    expect(handled.filter((k) => !allowed.has(k))).toEqual([]);
  });

  it("offers nothing that only makes sense outside a block", () => {
    const handled = Object.keys(buildSlashActionHandlers(deps()));
    const outside = handled.filter((k) =>
      /^(EnterInsert|ExitInsert|Yank|SelectRange|OpenPicker|OpenCommandPalette)/.test(k),
    );
    expect(outside).toEqual([]);
  });

  it("runs a block action against the id the slash was typed in", () => {
    const d = deps();
    buildSlashActionHandlers(d).IndentBlock!("b1");
    expect(d.blockOps.indent).toHaveBeenCalledWith("b1");
  });

  it("flips the fold flag from the block's current state", () => {
    const d = deps();
    buildSlashActionHandlers(d).ToggleCollapsed!("b1");
    expect(d.toggleCollapse).toHaveBeenCalledWith("b1", false);
  });
});

describe("slashActionRows", () => {
  it("lists a row per action that is full on mobile and has a handler", () => {
    const handlers = { IndentBlock: vi.fn() };
    const rows = slashActionRows(
      [
        support("IndentBlock", "indent"),
        support("ExportMarkdown", "export"),
        support("OutdentBlock", "outdent", missing),
      ],
      handlers,
    );
    expect(rows.commands).toEqual([
      { plugin_id: NATIVE_ACTION_PLUGIN_ID, command_id: "indent", title: "indent" },
    ]);
    expect(rows.kinds.get("indent")).toBe("IndentBlock");
  });

  it("drops a handled action the catalog does not call full", () => {
    const rows = slashActionRows([support("IndentBlock", "indent", missing)], {
      IndentBlock: vi.fn(),
    });
    expect(rows.commands).toEqual([]);
  });
});
