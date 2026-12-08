/**
 * A `native` catalog row with a chord the dispatcher can resolve.
 *
 * `CycleRegionFocus` binds `F6` in Normal mode for the TUI, and the
 * desktop declares it `native`: `keyboard-reach.ts` owns F6 here, so
 * the dispatcher has no handler on purpose (`shortcuts.support.test.ts`
 * forbids one). Resolving it must therefore stay quiet and leave the
 * key alone, not log "no handler is wired" on every press.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Binding } from "./api";

vi.mock("./api", async (importOriginal) => {
  const real = await importOriginal<typeof import("./api")>();
  const f6 = (mods = 0) => [{ mods, key: { kind: "Function", value: 6 } }];
  const row = (chord: unknown, kind: string) =>
    ({ chord, mode: "normal", action: { kind }, description: "" }) as unknown as Binding;
  return {
    ...real,
    listShortcutBindings: vi.fn(async () => [
      row(f6(), "CycleRegionFocus"),
      row(f6(real.MOD_SHIFT), "CycleRegionFocus"),
    ]),
    listActionSupport: vi.fn(async () => [
      {
        action: { kind: "CycleRegionFocus" },
        command: "cycle-region-focus",
        tui: { kind: "full", why: null },
        desktop: { kind: "native", why: null },
        mobile: { kind: "n/a", why: "single pane" },
      },
    ]),
    pluginKeybindings: vi.fn(async () => []),
  };
});

vi.mock("@outl/shared/api/commands", () => ({ pluginRun: vi.fn() }));

import { installShortcuts } from "./shortcuts";
import { setAppState } from "./store";

let uninstall: () => void;
const nudges: string[] = [];

/** Press a key; returns whether the page was allowed to handle it. */
function press(key: string, init: KeyboardEventInit = {}): boolean {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  document.body.dispatchEvent(e);
  return !e.defaultPrevented;
}

beforeEach(async () => {
  nudges.length = 0;
  uninstall = await installShortcuts({}, (msg) => void nudges.push(msg));
  setAppState({
    mode: "vim-normal",
    pickerOpen: false,
    settingsOpen: false,
    helpOpen: false,
  });
});

afterEach(() => {
  uninstall();
  vi.restoreAllMocks();
});

describe("a native action with a catalog chord", () => {
  it("F6 and Shift+F6 log nothing, nudge nothing, and stay with the page", () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    expect(press("F6")).toBe(true);
    expect(press("F6", { shiftKey: true })).toBe(true);
    expect(error).not.toHaveBeenCalled();
    expect(nudges).toEqual([]);
  });
});
