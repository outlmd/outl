import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../../lib/haptics", () => ({ haptic: () => {} }));

const COMMANDS = [
  { id: "cmd:openToday", label: "Open today", keywords: ["journal"] },
  { id: "cmd:openSearch", label: "Search pages", keywords: ["find"] },
];
let loadFails = false;
vi.mock("../../lib/toolbar-commands", () => ({
  builtinCommandDescriptors: () => COMMANDS,
  loadToolbarCommands: async () => {
    if (loadFails) throw new Error("no host");
    return COMMANDS;
  },
}));

const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (key: string) => store.get(key) ?? null,
  setItem: (key: string, value: string) => void store.set(key, value),
  removeItem: (key: string) => void store.delete(key),
  clear: () => store.clear(),
});

import {
  addCommandInStore,
  isOrderLocked,
  listContextEntries,
  readConfigFromStore,
  readSnapshotFromStore,
  type ToolbarContext,
} from "@outl/shared/toolbar";
import { ToolbarSettingsPage } from "./ToolbarSettingsPage";

let dispose: (() => void) | undefined;

const settle = () => new Promise((r) => setTimeout(r, 0));

function mount(): void {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <ToolbarSettingsPage />, host);
}

beforeEach(() => {
  store.clear();
  loadFails = false;
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

const all = <T extends Element = HTMLElement>(selector: string) => [
  ...document.body.querySelectorAll<T & HTMLElement>(selector),
];
const byLabel = (label: string) =>
  document.body.querySelector<HTMLButtonElement>(`[aria-label="${label}"]`)!;
const button = (label: string) =>
  all<HTMLButtonElement>("button").find((b) => b.textContent?.trim() === label)!;
const rowIds = () => all("[data-toolbar-row]").map((r) => r.dataset.toolbarRow);
const previewIds = () => all("[data-preview-item]").map((r) => r.dataset.previewItem);
const stored = (context: ToolbarContext) =>
  listContextEntries(context, readSnapshotFromStore(), COMMANDS).map((e) => e.id);
const lockSwitch = () =>
  all<HTMLButtonElement>('[role="switch"]').find((b) =>
    b.textContent?.includes("Lock Button Order"),
  );
const text = () => document.body.textContent ?? "";

function pointer(target: Element, type: string, clientY: number): void {
  target.dispatchEvent(
    new PointerEvent(type, { bubbles: true, pointerId: 1, clientY, button: 0 }),
  );
}

/** Give the rows a 50px-tall layout, which the test DOM does not compute. */
function layOut(): void {
  all("[data-toolbar-row]").forEach((row, i) => {
    row.getBoundingClientRect = () => ({ top: i * 50, height: 50 }) as DOMRect;
  });
}

describe("ToolbarSettingsPage", () => {
  it("switches the list and preview by segment; the lock is text only", () => {
    mount();
    expect(button("Text").getAttribute("aria-pressed")).toBe("true");
    expect(rowIds()).toContain("indent");
    expect(lockSwitch()).toBeDefined();

    button("Code").click();

    expect(button("Code").getAttribute("aria-pressed")).toBe("true");
    expect(button("Text").getAttribute("aria-pressed")).toBe("false");
    expect(rowIds()).toEqual(stored("code"));
    expect(previewIds()).toEqual(["newLine", ...stored("code"), "done"]);
    expect(lockSwitch()).toBeUndefined();
  });

  it("hides a button from the preview and keeps it listed", () => {
    mount();
    const toggle = byLabel("Show Indent");
    toggle.click();
    expect(previewIds()).not.toContain("indent");
    expect(rowIds()).toContain("indent");
    expect(byLabel("Show Indent").getAttribute("aria-checked")).toBe("false");
    // The row is updated in place, so focus is not lost.
    expect(byLabel("Show Indent")).toBe(toggle);
  });

  it("explains an empty preview when everything is hidden", () => {
    mount();
    button("Code").click();
    all<HTMLButtonElement>('[data-toolbar-row] [role="switch"]').forEach((s) => s.click());
    expect(previewIds()).toEqual(["newLine", "done"]);
    expect(text()).toContain("All buttons are hidden");
  });

  it("reorders with up and down, stopping at the ends", () => {
    mount();
    button("Code").click();
    const [first, second] = stored("code");
    expect(byLabel("Move Indent code up").disabled).toBe(true);

    byLabel("Move Indent code down").click();
    expect(rowIds().slice(0, 2)).toEqual([second, first]);
    expect(stored("code").slice(0, 2)).toEqual([second, first]);

    byLabel("Move Indent code up").click();
    expect(rowIds().slice(0, 2)).toEqual([first, second]);
  });

  it("keeps the move buttons reachable by name, drawn only on focus", () => {
    mount();
    button("Code").click();
    for (const name of ["Move Indent code up", "Move Indent code down"]) {
      expect(byLabel(name).classList).toContain("sr-only");
      expect(byLabel(name).classList).toContain("focus:not-sr-only");
    }
  });

  it("keeps focus on the moved row, even at an end of the list", () => {
    mount();
    button("Code").click();
    const down = byLabel("Move Indent code down");
    down.focus();
    down.click();
    expect(document.activeElement).toBe(down);

    const up = byLabel("Move Indent code up");
    up.focus();
    up.click();
    expect(up.disabled).toBe(true);
    expect(document.activeElement).toBe(down);
  });

  it("labels the preview and marks Restore Default as destructive", () => {
    mount();
    expect(all("h2").map((h) => h.textContent)).toContain("Preview");
    const label = button("Restore Default").querySelector("span span")!;
    expect(label.classList).toContain("text-(--color-outl-destructive)");
    expect(label.classList).not.toContain("text-(--color-outl-accent)");
  });

  it("commits a drag on drop only, from the handle alone", () => {
    mount();
    button("Code").click();
    layOut();
    const before = rowIds();
    const handle = byLabel("Drag Indent code");
    expect(handle.style.touchAction).toBe("none");
    expect(all("[data-toolbar-row] button").filter((b) => b.style.touchAction)).toHaveLength(
      before.length,
    );

    pointer(handle, "pointerdown", 25);
    pointer(handle, "pointermove", 130);
    expect(rowIds()).toEqual(before);
    expect(readConfigFromStore().contexts.code).toBeUndefined();
    pointer(handle, "pointerup", 130);

    const expected = [before[1], before[2], before[0], ...before.slice(3)];
    expect(rowIds()).toEqual(expected);
    expect(stored("code")).toEqual(expected);
  });

  it("drops nothing when the pointer is cancelled", () => {
    mount();
    button("Code").click();
    layOut();
    const before = rowIds();
    const handle = byLabel("Drag Indent code");
    pointer(handle, "pointerdown", 25);
    pointer(handle, "pointermove", 180);
    pointer(handle, "pointercancel", 180);
    pointer(handle, "pointerup", 180);
    expect(rowIds()).toEqual(before);
    expect(readConfigFromStore().contexts.code).toBeUndefined();
  });

  it("adds a command once, searching labels and keywords, then removes it", () => {
    mount();
    button("+ Add Command").click();
    const search = byLabel("Search commands") as unknown as HTMLInputElement;
    const type = (value: string) => {
      search.value = value;
      search.dispatchEvent(new Event("input", { bubbles: true }));
    };
    const offered = () => all("[data-command]").map((c) => c.dataset.command);

    type("TODAY\u0085journal");
    expect(offered()).toEqual(["cmd:openToday"]);
    type("pages");
    expect(offered()).toEqual(["cmd:openSearch"]);
    type("zzz");
    expect(offered()).toEqual([]);
    expect(text()).toContain("No matching commands.");

    type("");
    all<HTMLButtonElement>('[data-command="cmd:openToday"]')[0]!.click();
    expect(rowIds()).toContain("cmd:openToday");
    expect(previewIds()).toContain("cmd:openToday");

    button("+ Add Command").click();
    expect(offered()).toEqual(["cmd:openSearch"]);
    button("Cancel").click();

    byLabel("Remove Open today").click();
    expect(rowIds()).not.toContain("cmd:openToday");
  });

  it("says so when every command is already added", () => {
    for (const command of COMMANDS) addCommandInStore("text", command.id);
    mount();
    button("+ Add Command").click();
    expect(text()).toContain("Every command is already on this toolbar.");
  });

  it("offers Remove on command rows only", () => {
    mount();
    expect(all('[aria-label^="Remove "]')).toHaveLength(0);
  });

  it("marks a command of a missing plugin as Unavailable, even if loading fails", async () => {
    loadFails = true;
    addCommandInStore("text", "plugin:gone:run");
    mount();
    await settle();
    expect(text()).toContain("Unavailable");
    expect(previewIds()).not.toContain("plugin:gone:run");
    byLabel("Remove run").click();
    expect(text()).not.toContain("Unavailable");
  });

  it("locks the order on screen and unlocking removes only the lock", () => {
    mount();
    byLabel("Move Indent down").click();
    // Reordering the text row is itself a decision about position.
    expect(lockSwitch()!.getAttribute("aria-checked")).toBe("true");
    const moved = rowIds();

    lockSwitch()!.click();
    expect(isOrderLocked()).toBe(false);
    expect(readConfigFromStore().contexts.text).toBeDefined();
    // Back to usage order, which with no taps is the shipped one.
    expect(rowIds()).not.toEqual(moved);

    const onScreen = rowIds();
    lockSwitch()!.click();
    expect(isOrderLocked()).toBe(true);
    expect(rowIds()).toEqual(onScreen);
    expect(stored("text")).toEqual(onScreen);
  });

  it("asks before restoring, and cancelling changes nothing", () => {
    mount();
    button("Code").click();
    const original = rowIds();
    byLabel("Show Undo").click();
    byLabel("Move Indent code down").click();
    const edited = rowIds();

    button("Restore Default").click();
    expect(document.body.querySelector('[role="alertdialog"]')).not.toBeNull();
    button("Cancel").click();
    expect(rowIds()).toEqual(edited);
    expect(byLabel("Show Undo").getAttribute("aria-checked")).toBe("false");

    button("Restore Default").click();
    button("Restore").click();
    expect(document.body.querySelector('[role="alertdialog"]')).toBeNull();
    expect(rowIds()).toEqual(original);
    expect(byLabel("Show Undo").getAttribute("aria-checked")).toBe("true");
  });
});
