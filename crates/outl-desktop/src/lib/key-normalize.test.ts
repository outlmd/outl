import { describe, expect, it } from "vitest";

import { isTabKey, normalizedKey, shortcutKey } from "./key-normalize";

/** happy-dom may ignore `keyCode` in the init dict, so pin it by hand. */
function ev(init: KeyboardEventInit & { keyCode?: number }): KeyboardEvent {
  const { keyCode, ...rest } = init;
  const e = new KeyboardEvent("keydown", rest);
  if (keyCode !== undefined) {
    Object.defineProperty(e, "keyCode", { value: keyCode });
  }
  return e;
}

describe("normalizedKey", () => {
  it("maps the WebKitGTK Shift+Tab shape (ISO_Left_Tab) to Tab", () => {
    const e = ev({ key: "Unidentified", code: "Tab", keyCode: 9, shiftKey: true });
    expect(normalizedKey(e)).toBe("Tab");
    expect(isTabKey(e)).toBe(true);
  });

  it("returns e.key untouched for the macOS / Windows shape", () => {
    const e = ev({ key: "Tab", code: "Tab", keyCode: 9, shiftKey: true });
    expect(normalizedKey(e)).toBe("Tab");
    expect(isTabKey(e)).toBe(true);
  });

  it("falls back to keyCode 9 when code is empty", () => {
    const e = ev({ key: "Unidentified", code: "", keyCode: 9 });
    expect(normalizedKey(e)).toBe("Tab");
  });

  it("leaves unrelated Unidentified keys alone", () => {
    expect(normalizedKey(ev({ key: "Unidentified", code: "KeyQ", keyCode: 81 }))).toBe(
      "Unidentified",
    );
    expect(normalizedKey(ev({ key: "Unidentified" }))).toBe("Unidentified");
    expect(isTabKey(ev({ key: "Unidentified", code: "KeyQ", keyCode: 81 }))).toBe(false);
  });

  it("does not trust keyCode when code names another key", () => {
    const e = ev({ key: "Unidentified", code: "KeyQ", keyCode: 9 });
    expect(normalizedKey(e)).toBe("Unidentified");
  });

  it("never overrides a real key, even with keyCode 9", () => {
    expect(normalizedKey(ev({ key: "a", code: "Tab", keyCode: 9 }))).toBe("a");
    expect(isTabKey(ev({ key: "Enter", code: "Enter", keyCode: 13 }))).toBe(false);
  });

  it("treats plain Tab without shift as Tab", () => {
    expect(isTabKey(ev({ key: "Tab", code: "Tab", keyCode: 9 }))).toBe(true);
    expect(isTabKey(ev({ key: "Unidentified", code: "Tab", keyCode: 9 }))).toBe(true);
  });
});

describe("shortcutKey", () => {
  it.each([
    ["Russian", "в", "KeyD", "d"],
    ["Ukrainian", "і", "KeyS", "s"],
    ["Greek", "ξ", "KeyJ", "j"],
    ["Hebrew", "ג", "KeyD", "d"],
    ["Arabic, two characters on one key", "لا", "KeyB", "b"],
    ["Thai, a vowel mark", "ี", "KeyU", "u"],
    ["Russian, a letter on the bracket key", "х", "BracketLeft", "["],
    ["Russian, a letter on the bracket key", "ъ", "BracketRight", "]"],
  ])("reads a %s letter from its physical key (%s)", (_layout, key, code, expected) => {
    expect(shortcutKey(ev({ key, code }))).toBe(expected);
  });

  it.each([
    ["AZERTY", "a", "KeyQ"],
    ["Dvorak", "e", "KeyD"],
    ["Portuguese", "ç", "Semicolon"],
    ["Russian colon, on the 6 key", ":", "Digit6"],
    ["Russian slash, on the backslash key", "/", "Backslash"],
    ["Russian letter on a key no binding reads", "ж", "Semicolon"],
    ["named key", "Enter", "Enter"],
  ])("keeps the printed key: %s", (_layout, key, code) => {
    expect(shortcutKey(ev({ key, code }))).toBe(key);
  });

  it("leaves AltGr typing alone", () => {
    const e = ev({ key: "ґ", code: "KeyU", ctrlKey: true, altKey: true });
    Object.defineProperty(e, "getModifierState", { value: (m: string) => m === "AltGraph" });
    expect(shortcutKey(e)).toBe("ґ");
  });

  it("keeps the letter when the event carries no code", () => {
    expect(shortcutKey({ key: "в" })).toBe("в");
  });
});
