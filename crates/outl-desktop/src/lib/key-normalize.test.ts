import { describe, expect, it } from "vitest";

import { isTabKey, normalizedKey } from "./key-normalize";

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
