import { beforeEach, describe, expect, it } from "vitest";
import { CONTEXT_DEFAULTS, MIDDLE_ORDER, type ToolbarContext } from "./actions";
import { readConfigFromStore } from "./config";
import {
  addCommandInStore,
  parseItemId,
  readSnapshotFromStore,
  removeCommandInStore,
  reorderInStore,
  resolveContextItems,
  resolveToolbarConfig,
  restoreDefaultInStore,
  setHiddenInStore,
  type ToolbarCommandDescriptor,
} from "./items";
import { isOrderLocked, lockOrderInStore } from "./lock";
import { readCountsFromStore, recordToStore } from "./mfu";

const PLUGIN = "plugin:dates:insert";
const commands: ToolbarCommandDescriptor[] = [{ id: PLUGIN, label: "Insert date" }];

const row = (context: ToolbarContext, available = commands) =>
  resolveContextItems(context, readSnapshotFromStore(), available).map((e) => e.id);

beforeEach(() => localStorage.clear());

describe("defaults", () => {
  it("gives each context its own row", () => {
    const all = resolveToolbarConfig(readSnapshotFromStore(), []);
    for (const context of ["text", "code", "table"] as const) {
      expect(all[context].map((e) => e.id)).toEqual(CONTEXT_DEFAULTS[context]);
    }
  });
});

describe("compatibility with the usage order and the lock", () => {
  it("follows usage on an unconfigured text row", () => {
    recordToStore("redo");
    expect(row("text")[0]).toBe("redo");
    expect(row("code")).toEqual(CONTEXT_DEFAULTS.code);
  });

  it("follows the lock over usage", () => {
    lockOrderInStore(MIDDLE_ORDER);
    recordToStore("redo");
    expect(row("text")).toEqual(MIDDLE_ORDER);
  });

  it("keeps following usage after a hide or an add", () => {
    setHiddenInStore("text", "bold", true);
    addCommandInStore("text", PLUGIN);
    recordToStore("redo");
    expect(isOrderLocked()).toBe(false);
    expect(row("text")[0]).toBe("redo");
    expect(row("text")).not.toContain("bold");
    expect(row("text").at(-1)).toBe(PLUGIN);
  });

  it("locks on reorder", () => {
    const order = [...MIDDLE_ORDER].reverse();
    reorderInStore("text", order);
    recordToStore("indent");
    expect(isOrderLocked()).toBe(true);
    expect(row("text")).toEqual(order);
  });

  it("never locks text when another context is reordered", () => {
    reorderInStore("code", [...CONTEXT_DEFAULTS.code].reverse());
    expect(isOrderLocked()).toBe(false);
    expect(row("code")).toEqual([...CONTEXT_DEFAULTS.code].reverse());
  });

  it("never counts context-only actions", () => {
    recordToStore("codeIndent");
    expect(readCountsFromStore()).toEqual({});
  });
});

describe("hidden and pinned", () => {
  it("can hide every middle button and never lists pinned ones", () => {
    for (const id of CONTEXT_DEFAULTS.code) setHiddenInStore("code", id, true);
    setHiddenInStore("code", "done", true);
    expect(row("code")).toEqual([]);
    reorderInStore("table", ["done", "bold", "newLine"]);
    expect(row("table")).not.toContain("done");
    expect(row("table")).not.toContain("newLine");
  });
});

describe("custom commands", () => {
  it("disappears with its plugin and returns in place", () => {
    addCommandInStore("code", PLUGIN);
    const order = [PLUGIN, ...CONTEXT_DEFAULTS.code];
    reorderInStore("code", order);
    expect(row("code", [])).toEqual(CONTEXT_DEFAULTS.code);
    setHiddenInStore("code", "undo", true);
    expect(readConfigFromStore().contexts.code?.order).toContain(PLUGIN);
    expect(row("code")[0]).toBe(PLUGIN);
    removeCommandInStore("code", PLUGIN);
    expect(row("code")).not.toContain(PLUGIN);
  });

  it("parses ids", () => {
    expect(parseItemId("cmd:openSearch")).toEqual({ kind: "command", action: "openSearch" });
    expect(parseItemId(PLUGIN)).toEqual({ kind: "plugin", pluginId: "dates", commandId: "insert" });
    expect(parseItemId("cmd:")).toBeNull();
    expect(parseItemId("plugin:x")).toBeNull();
    expect(parseItemId("constructor")).toBeNull();
  });
});

describe("restore default", () => {
  it("drops one context and keeps a locked text row locked", () => {
    reorderInStore("text", [...MIDDLE_ORDER].reverse());
    setHiddenInStore("code", "undo", true);
    recordToStore("redo");
    restoreDefaultInStore("text");
    expect(isOrderLocked()).toBe(true);
    expect(readCountsFromStore()).toEqual({});
    expect(row("text")).toEqual(MIDDLE_ORDER);
    expect(row("code")).not.toContain("undo");
  });
});
