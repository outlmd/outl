/**
 * The plugin chord list is a plugin call. A host that never answers must not
 * keep the dispatcher from installing: the app's own chords work at once and
 * a plugin's join when its list arrives.
 */
import { afterEach, describe, expect, it, vi } from "vitest";

import { MOD_CTRL, MOD_SHIFT, type Binding, type PluginKeybinding } from "./api";

const pluginRun = vi.hoisted(() => vi.fn(async () => ({
  applied: 0, notifications: [], errors: [], views: [],
})));
const bindings = vi.hoisted(() => ({
  pluginKeybindings: vi.fn<() => Promise<PluginKeybinding[]>>(),
}));

vi.mock("./api", async (importOriginal) => {
  const real = await importOriginal<typeof import("./api")>();
  return {
    ...real,
    listShortcutBindings: vi.fn(async () => [] as Binding[]),
    listActionSupport: vi.fn(async () => []),
    pluginKeybindings: bindings.pluginKeybindings,
  };
});
vi.mock("@outl/shared/api/commands", () => ({ pluginRun }));
vi.mock("./plugin-run", () => ({ runPluginCommand: pluginRun }));

import { installShortcuts } from "./shortcuts";

let uninstall: (() => void) | undefined;
afterEach(() => {
  uninstall?.();
  uninstall = undefined;
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

const chordKb = (mods: number, ch: string): PluginKeybinding => ({
  chord: [{ mods, key: { kind: "Char", value: ch } }],
  mode: "global",
  plugin_id: "acme",
  command_id: "go",
  description: "",
});

function press(key: string, init: KeyboardEventInit = {}) {
  document.body.dispatchEvent(
    new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }),
  );
}

describe("installShortcuts and the plugin chord list", () => {
  it("installs at once when pluginKeybindings never resolves", async () => {
    bindings.pluginKeybindings.mockReturnValue(new Promise(() => {}));
    const outcome = await Promise.race([
      installShortcuts({}).then((u) => ((uninstall = u), "installed")),
      new Promise<string>((r) => setTimeout(() => r("hung"), 200)),
    ]);
    expect(outcome).toBe("installed");
  });

  it("adds a plugin chord when the list arrives, and refuses a bare one with a warning", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    bindings.pluginKeybindings.mockResolvedValue([
      chordKb(MOD_CTRL | MOD_SHIFT, "e"),
      chordKb(0, "q"),
    ]);
    uninstall = await installShortcuts({});
    await vi.waitFor(() =>
      expect(warn.mock.calls.some((c) => String(c[0]).includes("acme"))).toBe(true),
    );

    press("e", { ctrlKey: true, shiftKey: true });
    await vi.waitFor(() => expect(pluginRun).toHaveBeenCalledWith("acme", "go"));
    pluginRun.mockClear();
    press("q");
    await new Promise((r) => setTimeout(r, 20));
    expect(pluginRun).not.toHaveBeenCalled();
  });
});
