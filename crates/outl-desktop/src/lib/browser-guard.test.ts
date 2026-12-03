/**
 * The embedded browser never answers a key outl owns the window for.
 *
 * Every row of `browser-guard.chords.json` gets `preventDefault` and keeps
 * propagating, so the catalog dispatcher (`installShortcuts`) still sees
 * it and still runs the chord or shows the nudge. That no row takes a key
 * away from a catalog binding is pinned on the Rust side, against the real
 * `outl_shortcuts::default_bindings()`: `src-tauri/tests/browser_guard.rs`.
 */
import { afterEach, describe, expect, it } from "vitest";

import { MOD_ALT, MOD_CTRL, MOD_META, MOD_SHIFT } from "./api";
import { GUARDED, installBrowserGuard } from "./browser-guard";
import type { Chord } from "./api";

function initFor(chord: Chord): KeyboardEventInit {
  const k = chord.key;
  let key: string;
  if (k.kind === "Char") key = k.value;
  else if (k.kind === "Function") key = `F${k.value}`;
  else if (k.kind === "Left") key = "ArrowLeft";
  else if (k.kind === "Right") key = "ArrowRight";
  else throw new Error(`no fixture for ${k.kind}`);
  return {
    key,
    ctrlKey: (chord.mods & MOD_CTRL) !== 0,
    altKey: (chord.mods & MOD_ALT) !== 0,
    shiftKey: (chord.mods & MOD_SHIFT) !== 0,
    metaKey: (chord.mods & MOD_META) !== 0,
  };
}

/** Dispatches on `target` and reports what a later bubble listener saw. */
function press(init: KeyboardEventInit, target: EventTarget = document.body) {
  const e = new KeyboardEvent("keydown", { ...init, bubbles: true, cancelable: true });
  let reached = false;
  const later = () => {
    reached = true;
  };
  window.addEventListener("keydown", later);
  target.dispatchEvent(e);
  window.removeEventListener("keydown", later);
  return { prevented: e.defaultPrevented, reached };
}

let off: (() => void) | undefined;
afterEach(() => {
  off?.();
  off = undefined;
  document.body.innerHTML = "";
});

describe("browser accelerator guard", () => {
  it("prevents every row and never stops propagation", () => {
    off = installBrowserGuard({ dev: false });
    expect(GUARDED.length).toBeGreaterThan(10);
    for (const row of GUARDED) {
      const r = press(initFor(row.chord));
      expect(r, row.why).toEqual({ prevented: true, reached: true });
    }
  });

  it("covers reload on both platform spellings and F5", () => {
    off = installBrowserGuard({ dev: false });
    expect(press({ key: "F5" }).prevented).toBe(true);
    expect(press({ key: "r", ctrlKey: true }).prevented).toBe(true);
    expect(press({ key: "R", ctrlKey: true, shiftKey: true }).prevented).toBe(true);
    expect(press({ key: "r", metaKey: true }).prevented).toBe(true);
  });

  it("leaves the devtools chords alone in a dev build", () => {
    off = installBrowserGuard({ dev: true });
    for (const row of GUARDED.filter((r) => r.devtools)) {
      expect(press(initFor(row.chord)).prevented, row.why).toBe(false);
    }
    expect(press({ key: "F5" }).prevented).toBe(true);
  });

  it("leaves Alt+arrows to a text field, where they move by word on macOS", () => {
    off = installBrowserGuard({ dev: false });
    const ta = document.createElement("textarea");
    document.body.append(ta);
    expect(press({ key: "ArrowLeft", altKey: true }, ta).prevented).toBe(false);
    expect(press({ key: "ArrowRight", altKey: true }, ta).prevented).toBe(false);
    expect(press({ key: "ArrowLeft", altKey: true }).prevented).toBe(true);
  });

  it("never touches select-all, copy, or plain typing", () => {
    off = installBrowserGuard({ dev: false });
    expect(press({ key: "a", metaKey: true }).prevented).toBe(false);
    expect(press({ key: "a", ctrlKey: true }).prevented).toBe(false);
    expect(press({ key: "c", metaKey: true }).prevented).toBe(false);
    expect(press({ key: "r" }).prevented).toBe(false);
    expect(press({ key: "F2" }).prevented).toBe(false);
  });

  it("keeps the mouse back / forward buttons from navigating the webview", () => {
    off = installBrowserGuard({ dev: false });
    const click = (button: number) => {
      const e = new MouseEvent("auxclick", { button, bubbles: true, cancelable: true });
      document.body.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(click(3)).toBe(true);
    expect(click(4)).toBe(true);
    expect(click(1)).toBe(false);
  });

  it("detaches on cleanup", () => {
    installBrowserGuard({ dev: false })();
    expect(press({ key: "F5" }).prevented).toBe(false);
  });
});
