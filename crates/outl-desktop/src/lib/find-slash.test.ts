/**
 * `/` in Normal opens the find bar, through the catalog lookup like any
 * other chord, and is plain text inside a block, where a `/` at a word
 * start is the inline slash menu.
 *
 * Its own file because `FindBar.test.tsx` sits at the size ratchet; the
 * bar itself is not rendered here, the session is what `/` opens.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Binding } from "./api";

vi.mock("./api", async (importOriginal) => {
  const real = await importOriginal<typeof import("./api")>();
  // The catalog's `Normal` row (`outl-shortcuts/src/defaults/find.rs`):
  // `slash_finds_in_page_from_normal_only` pins the Rust side.
  const bindings = [
    {
      chord: [{ mods: 0, key: { kind: "Char", value: "/" } }],
      mode: "normal",
      action: { kind: "FindInPage" },
      description: "",
    },
  ] as Binding[];
  return {
    ...real,
    listShortcutBindings: vi.fn(async () => bindings),
    listActionSupport: vi.fn(async () => []),
    pluginKeybindings: vi.fn(async () => []),
  };
});

import { findOrigin, openFind, resetFindSessionForTests } from "./find-session";
import { installShortcuts } from "./shortcuts";
import { setAppState } from "./store";

let uninstall: (() => void) | undefined;

beforeEach(async () => {
  setAppState({ mode: "normal", selectedBlockId: null, editingBlockId: null } as never);
  uninstall = await installShortcuts({ FindInPage: openFind });
});

afterEach(() => {
  uninstall?.();
  resetFindSessionForTests();
  document.body.innerHTML = "";
});

function slash(): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { key: "/", bubbles: true, cancelable: true });
  (document.activeElement ?? document.body).dispatchEvent(e);
  return e;
}

describe("/ in Normal", () => {
  it("opens the find bar and keeps the key", async () => {
    const e = slash();
    await Promise.resolve();
    expect(e.defaultPrevented).toBe(true);
    expect(findOrigin()).not.toBeNull();
  });

  it("is text inside a block, where it starts the inline slash menu", async () => {
    const ta = document.createElement("textarea");
    document.body.appendChild(ta);
    ta.focus();
    setAppState("editingBlockId", "a");
    const e = slash();
    await Promise.resolve();
    expect(e.defaultPrevented).toBe(false);
    expect(findOrigin()).toBeNull();
  });
});
