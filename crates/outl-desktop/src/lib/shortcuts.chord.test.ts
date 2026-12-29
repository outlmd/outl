import { describe, expect, it } from "vitest";

import { MOD_CTRL, MOD_META, MOD_SHIFT } from "./api";
import { eventToChord } from "./shortcuts";

const ev = (init: KeyboardEventInit) => new KeyboardEvent("keydown", init);

describe("eventToChord", () => {
  it("keeps SHIFT on Space, so Cmd/Ctrl+Shift+Space reaches QuickCapture", () => {
    expect(eventToChord(ev({ key: " ", metaKey: true, shiftKey: true }))).toEqual({
      mods: MOD_META | MOD_SHIFT,
      key: { kind: "Space" },
    });
    expect(eventToChord(ev({ key: " ", ctrlKey: true, shiftKey: true }))?.mods).toBe(
      MOD_CTRL | MOD_SHIFT,
    );
  });

  it("still drops SHIFT on a shifted symbol like ?", () => {
    expect(eventToChord(ev({ key: "?", shiftKey: true }))).toEqual({
      mods: 0,
      key: { kind: "Char", value: "?" },
    });
  });

  it("reads the WebKitGTK Shift+Tab shape (key Unidentified, code Tab) as Shift+Tab", () => {
    const e = ev({ key: "Unidentified", code: "Tab", shiftKey: true });
    Object.defineProperty(e, "keyCode", { value: 9 });
    expect(eventToChord(e)).toEqual({ mods: MOD_SHIFT, key: { kind: "Tab" } });
  });

  it("gives a real Shift+Tab the same chord", () => {
    expect(eventToChord(ev({ key: "Tab", code: "Tab", shiftKey: true }))).toEqual({
      mods: MOD_SHIFT,
      key: { kind: "Tab" },
    });
  });

  it("gives a non-Latin letter the chord of its physical key", () => {
    expect(eventToChord(ev({ key: "в", code: "KeyD" }))).toEqual({
      mods: 0,
      key: { kind: "Char", value: "d" },
    });
    // Shift+I, so the letter has to count as a letter and keep its SHIFT bit.
    expect(eventToChord(ev({ key: "Ш", code: "KeyI", shiftKey: true }))).toEqual({
      mods: MOD_SHIFT,
      key: { kind: "Char", value: "i" },
    });
    expect(eventToChord(ev({ key: "з", code: "KeyP", ctrlKey: true }))).toEqual({
      mods: MOD_CTRL,
      key: { kind: "Char", value: "p" },
    });
  });

  it("still ignores an Unidentified key that is not Tab", () => {
    expect(eventToChord(ev({ key: "Unidentified", code: "KeyQ" }))).toBeNull();
  });
});
