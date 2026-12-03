import { afterEach, describe, expect, it, vi } from "vitest";

import {
  layoutNativeMenu,
  openNativeMenu,
  setNativeMenuBackend,
  type NativeMenuEntry,
  type NativeMenuBackend,
} from "./native-menu";

/**
 * The OS menu itself cannot be driven from Vitest, so the seam records
 * what would have been built and lets a case pick an item.
 */
function fakeBackend() {
  const opened: NativeMenuEntry[][] = [];
  const closed: number[] = [];
  const backend: NativeMenuBackend = {
    open: vi.fn(async (entries: NativeMenuEntry[]) => {
      const n = opened.push(entries) - 1;
      return { close: async () => void closed.push(n) };
    }),
  };
  return { backend, opened, closed };
}

function pick(entries: NativeMenuEntry[], text: string) {
  const hit = entries.find((e) => e.kind === "item" && e.text === text);
  if (!hit || hit.kind !== "item") throw new Error(`no item ${text}`);
  hit.action();
}

afterEach(() => setNativeMenuBackend(null));

describe("layoutNativeMenu", () => {
  it("keeps the caller's order for ordinary rows", () => {
    const entries = layoutNativeMenu([
      { id: "a", label: "A", onSelect: () => {} },
      { id: "b", label: "B", onSelect: () => {} },
    ]);
    expect(entries.map((e) => (e.kind === "item" ? e.text : e.item))).toEqual(["A", "B"]);
  });

  it("puts a destructive row last, after a separator", () => {
    // A native menu cannot paint a row red, so position is the warning.
    const entries = layoutNativeMenu([
      { id: "del", label: "Delete", destructive: true, onSelect: () => {} },
      { id: "a", label: "Indent", onSelect: () => {} },
    ]);
    expect(entries.map((e) => (e.kind === "item" ? e.text : e.item))).toEqual([
      "Indent",
      "Separator",
      "Delete",
    ]);
  });

  it("draws no separator when nothing precedes the destructive row", () => {
    const entries = layoutNativeMenu([
      { id: "del", label: "Delete", destructive: true, onSelect: () => {} },
    ]);
    expect(entries).toHaveLength(1);
  });

  it("passes the OS Copy through as a predefined item", () => {
    const entries = layoutNativeMenu([
      { predefined: "Copy" },
      { id: "a", label: "Copy block ref", onSelect: () => {} },
    ]);
    expect(entries[0]).toEqual({ kind: "predefined", item: "Copy" });
  });

  it("namespaces item ids away from the app menu's", () => {
    // `menu.rs` routes app-menu clicks by id; a popup id must never
    // collide with one of those.
    const [entry] = layoutNativeMenu([{ id: "copyBlockRef", label: "x", onSelect: () => {} }]);
    expect(entry.kind === "item" && entry.id).toBe("ctx:copyBlockRef");
  });
});

describe("openNativeMenu", () => {
  it("opens nothing for no rows", async () => {
    const { backend } = fakeBackend();
    setNativeMenuBackend(backend);
    expect(await openNativeMenu([])).toBe(false);
    expect(backend.open).not.toHaveBeenCalled();
  });

  it("fires the picked row's onSelect", async () => {
    const { backend, opened } = fakeBackend();
    setNativeMenuBackend(backend);
    const onSelect = vi.fn();
    expect(await openNativeMenu([{ id: "a", label: "Indent", onSelect }])).toBe(true);
    pick(opened[0], "Indent");
    expect(onSelect).toHaveBeenCalledTimes(1);
  });

  it("closes the previous menu before the next one opens", async () => {
    const { backend, closed } = fakeBackend();
    setNativeMenuBackend(backend);
    await openNativeMenu([{ id: "a", label: "A", onSelect: () => {} }]);
    expect(closed).toEqual([]);
    await openNativeMenu([{ id: "b", label: "B", onSelect: () => {} }]);
    expect(closed).toEqual([0]);
  });

  it("rejects when the OS refuses, so the caller can say so", async () => {
    setNativeMenuBackend({ open: () => Promise.reject(new Error("no menu")) });
    await expect(
      openNativeMenu([{ id: "a", label: "A", onSelect: () => {} }]),
    ).rejects.toThrow("no menu");
  });
});
