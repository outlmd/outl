/**
 * Edit → Select All on macOS (`menu://select-all`, `menu.rs`): the text
 * of a focused field, every block otherwise.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const events = vi.hoisted(() => ({ listen: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => events);

import {
  MENU_SELECT_ALL_EVENT,
  installMenuSelectAll,
  runMenuSelectAll,
} from "./select-all";
import { setAppState } from "./store";

beforeEach(() => {
  events.listen.mockReset();
  setAppState({ pickerOpen: false, settingsOpen: false, helpOpen: false });
});

afterEach(() => {
  document.body.innerHTML = "";
  (document.activeElement as HTMLElement | null)?.blur?.();
});

function focused<T extends HTMLElement>(el: T): T {
  document.body.appendChild(el);
  el.focus();
  return el;
}

describe("runMenuSelectAll", () => {
  it("selects the whole text of a focused textarea, never the blocks", () => {
    const ta = focused(document.createElement("textarea"));
    ta.value = "hello world";
    ta.setSelectionRange(2, 2);
    const SelectAllBlocks = vi.fn();
    runMenuSelectAll({ SelectAllBlocks });
    expect([ta.selectionStart, ta.selectionEnd]).toEqual([0, 11]);
    expect(SelectAllBlocks).not.toHaveBeenCalled();
  });

  it("selects the whole text of a focused input", () => {
    const input = focused(document.createElement("input"));
    input.value = "title";
    const SelectAllBlocks = vi.fn();
    runMenuSelectAll({ SelectAllBlocks });
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 5]);
    expect(SelectAllBlocks).not.toHaveBeenCalled();
  });

  it("selects every block when no field has focus", () => {
    const SelectAllBlocks = vi.fn();
    runMenuSelectAll({ SelectAllBlocks });
    expect(SelectAllBlocks).toHaveBeenCalledOnce();
  });

  it("leaves the blocks alone under an overlay with no field focused", () => {
    setAppState("helpOpen", true);
    const SelectAllBlocks = vi.fn();
    runMenuSelectAll({ SelectAllBlocks });
    expect(SelectAllBlocks).not.toHaveBeenCalled();
  });
});

describe("installMenuSelectAll", () => {
  it("runs select-all when the native menu emits its event", async () => {
    const unlisten = vi.fn();
    events.listen.mockResolvedValue(unlisten);
    const SelectAllBlocks = vi.fn();
    const dispose = installMenuSelectAll({ SelectAllBlocks });
    expect(events.listen.mock.calls[0][0]).toBe(MENU_SELECT_ALL_EVENT);
    events.listen.mock.calls[0][1]();
    expect(SelectAllBlocks).toHaveBeenCalledOnce();
    await Promise.resolve();
    dispose();
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("detaches a listener that resolves after teardown", async () => {
    const unlisten = vi.fn();
    let resolve!: (u: () => void) => void;
    events.listen.mockReturnValue(new Promise((r) => (resolve = r)));
    const dispose = installMenuSelectAll({});
    dispose();
    resolve(unlisten);
    await vi.waitFor(() => expect(unlisten).toHaveBeenCalledOnce());
  });

  it("survives a host with no event bridge", async () => {
    events.listen.mockRejectedValue(new Error("no tauri"));
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const dispose = installMenuSelectAll({});
    await vi.waitFor(() => expect(warn).toHaveBeenCalled());
    dispose();
    warn.mockRestore();
  });

  it("is the event name the Rust menu emits", () => {
    expect(MENU_SELECT_ALL_EVENT).toBe("menu://select-all");
  });
});
