import { describe, expect, it, vi } from "vitest";

import { MOD_ALT, MOD_CTRL, MOD_META, MOD_SHIFT, type PluginKeybinding } from "./api";
import { vetPluginKeybindings } from "./plugin-keybindings";

function kb(mods: number, key: PluginKeybinding["chord"][number]["key"], plugin = "acme"): PluginKeybinding {
  return {
    chord: [{ mods, key }],
    mode: "global",
    plugin_id: plugin,
    command_id: "go",
    description: "",
  };
}

describe("vetPluginKeybindings", () => {
  it("drops a bare Space and Shift+e, and warns naming the plugin", () => {
    const warn = vi.fn();
    const kept = vetPluginKeybindings(
      [kb(0, { kind: "Space" }, "acme"), kb(MOD_SHIFT, { kind: "Char", value: "e" }, "bad.plugin")],
      warn,
    );
    expect(kept).toEqual([]);
    expect(warn).toHaveBeenCalledTimes(2);
    expect(warn.mock.calls[0][0]).toContain("acme");
    expect(warn.mock.calls[0][0]).toContain("needs Ctrl, Alt or Cmd");
    expect(warn.mock.calls[1][0]).toContain("bad.plugin");
  });

  it("keeps Ctrl, Alt and Meta chords, Ctrl+Shift+e included", () => {
    const warn = vi.fn();
    const list = [
      kb(MOD_CTRL | MOD_SHIFT, { kind: "Char", value: "e" }),
      kb(MOD_ALT, { kind: "Char", value: "x" }),
      kb(MOD_META, { kind: "Space" }),
    ];
    expect(vetPluginKeybindings(list, warn)).toEqual(list);
    expect(warn).not.toHaveBeenCalled();
  });

  it("allows F1 to F12 bare, and refuses a bare function key outside that range", () => {
    const warn = vi.fn();
    const f1 = kb(0, { kind: "Function", value: 1 });
    const f12 = kb(MOD_SHIFT, { kind: "Function", value: 12 });
    const f13 = kb(0, { kind: "Function", value: 13 });
    expect(vetPluginKeybindings([f1, f12, f13], warn)).toEqual([f1, f12]);
    expect(warn).toHaveBeenCalledTimes(1);
  });

  it("looks at the first chord of a sequence", () => {
    const warn = vi.fn();
    const seq: PluginKeybinding = {
      ...kb(0, { kind: "Char", value: "g" }),
      chord: [
        { mods: 0, key: { kind: "Char", value: "g" } },
        { mods: MOD_CTRL, key: { kind: "Char", value: "x" } },
      ],
    };
    expect(vetPluginKeybindings([seq], warn)).toEqual([]);
  });

  it("drops an empty chord", () => {
    const warn = vi.fn();
    expect(vetPluginKeybindings([{ ...kb(0, { kind: "Space" }), chord: [] }], warn)).toEqual([]);
    expect(warn).toHaveBeenCalledTimes(1);
  });
});
