import { afterEach, describe, expect, it, vi } from "vitest";

import { setNativeMenuBackend, type NativeMenuEntry } from "./native-menu";
import { openPageMenu, pageMenuRows } from "./page-menu";
import { appState, setAppState } from "./store";

afterEach(() => setNativeMenuBackend(null));

describe("pageMenuRows", () => {
  it("uses the labels mobile's page sheet uses", () => {
    const rows = pageMenuRows({ onRename: () => {}, onMerge: () => {}, onDelete: () => {} });
    expect(rows.map((r) => ("label" in r ? r.label : r.predefined))).toEqual([
      "Rename page...",
      "Merge into...",
      "Delete page",
    ]);
    expect(rows.at(-1)).toMatchObject({ destructive: true });
  });

  it("offers only what the row answers", () => {
    expect(pageMenuRows({ onRename: () => {} })).toHaveLength(1);
    expect(pageMenuRows({})).toEqual([]);
  });
});

describe("openPageMenu", () => {
  it("draws Delete last, after a separator, and fires the picked row", async () => {
    const opened: NativeMenuEntry[][] = [];
    setNativeMenuBackend({
      open: async (e) => {
        opened.push(e);
        return { close: async () => {} };
      },
    });
    const onDelete = vi.fn();
    openPageMenu({ onRename: () => {}, onDelete });
    await Promise.resolve();
    await Promise.resolve();
    expect(opened[0].map((e) => (e.kind === "item" ? e.text : e.item))).toEqual([
      "Rename page...",
      "Separator",
      "Delete page",
    ]);
    const del = opened[0].at(-1);
    if (del?.kind === "item") del.action();
    expect(onDelete).toHaveBeenCalledTimes(1);
  });

  it("opens nothing for a journal row", async () => {
    const open = vi.fn();
    setNativeMenuBackend({ open });
    openPageMenu({});
    await Promise.resolve();
    expect(open).not.toHaveBeenCalled();
  });

  it("puts a refusal on the status line", async () => {
    setAppState("lastError", null);
    setNativeMenuBackend({ open: () => Promise.reject(new Error("refused")) });
    openPageMenu({ onRename: () => {} });
    for (let i = 0; i < 4; i++) await Promise.resolve();
    expect(appState.lastError).toBe("refused");
  });
});
