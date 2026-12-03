/**
 * The main window's capability grants the clipboard in both directions.
 *
 * `lib/os-clipboard.ts` reads and writes through
 * `@tauri-apps/plugin-clipboard-manager`, and a permission missing here
 * fails only at runtime, on a real window: the plugin call rejects, and
 * `yy` / `p` report an error on a build every test passed. This client
 * shipped exactly that with `allow-read-text` alone.
 */
import { describe, expect, it } from "vitest";

import capability from "../../src-tauri/capabilities/default.json";

describe("capabilities/default.json", () => {
  it("grants the clipboard plugin both read and write of text", () => {
    const granted = capability.permissions.filter(
      (p): p is string => typeof p === "string",
    );
    expect(granted).toContain("clipboard-manager:allow-read-text");
    expect(granted).toContain("clipboard-manager:allow-write-text");
  });

  // `data-tauri-drag-region` (lib/window-chrome.ts) calls these two, and
  // `core:default` grants neither: without them a press on the strip
  // fails silently and the macOS window cannot be moved.
  it("grants the window drag and the double-click zoom", () => {
    const granted = capability.permissions.filter(
      (p): p is string => typeof p === "string",
    );
    expect(granted).toContain("core:window:allow-start-dragging");
    expect(granted).toContain("core:window:allow-internal-toggle-maximize");
  });

  it("is scoped to the main window, where the clipboard is used", () => {
    expect(capability.windows).toEqual(["main"]);
  });
});
