import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

import {
  WINDOW_CHROME_ATTR,
  dragRegion,
  installWindowChrome,
  windowChromeFor,
} from "./window-chrome";

describe("windowChromeFor", () => {
  it("is the vibrant overlay only inside a Tauri webview on macOS", () => {
    expect(windowChromeFor({ mac: true, tauri: true })).toBe("mac-vibrant");
  });

  it("is nothing on Linux and Windows, whose windows stay opaque", () => {
    expect(windowChromeFor({ mac: false, tauri: true })).toBeNull();
  });

  it("is nothing in a plain browser on a Mac (`bun run dev`)", () => {
    // The page would go transparent over a browser tab, which is white.
    expect(windowChromeFor({ mac: true, tauri: false })).toBeNull();
  });
});

describe("installWindowChrome", () => {
  it("marks the root with the chrome it resolved", () => {
    const root = document.createElement("html");
    installWindowChrome(root, { mac: true, tauri: true });
    expect(root.getAttribute(WINDOW_CHROME_ATTR)).toBe("mac-vibrant");
  });

  it("leaves the root unmarked off macOS", () => {
    const root = document.createElement("html");
    installWindowChrome(root, { mac: false, tauri: true });
    expect(root.hasAttribute(WINDOW_CHROME_ATTR)).toBe(false);
  });
});

describe("dragRegion", () => {
  it("is the bare attribute value under the overlay title bar", () => {
    // Bare, never "deep": only a press on the strip itself drags, so the
    // title (the rename door) and every button inside stay clickable.
    expect(dragRegion("mac-vibrant")).toBe("");
  });

  it("is absent where the OS draws its own title bar", () => {
    expect(dragRegion(null)).toBeUndefined();
  });
});

describe("styles.css", () => {
  const css = readFileSync(resolve(__dirname, "../styles.css"), "utf8");

  it("only goes transparent under the mark", () => {
    // Every `transparent` page background sits behind the attribute, so a
    // window without the material (Linux, Windows, a browser) stays opaque.
    const rule = /:root\[data-window-chrome="mac-vibrant"\][^{]*\{[^}]*background-color:\s*transparent\s*!important/;
    expect(css).toMatch(rule);
  });

  it("goes transparent only once the shell's sidebar is mounted", () => {
    // Loading, the workspace picker and onboarding have no tinted region,
    // so theme text over the bare material (which follows the OS
    // appearance, not the theme) would be unreadable on them.
    const rules = css.replace(/\/\*[\s\S]*?\*\//g, "");
    const selectors = [...rules.matchAll(/([^{}]+)\{[^}]*background-color:\s*transparent\s*!important/g)]
      .flatMap((m) => m[1].split(","))
      .map((sel) => sel.trim())
      .filter(Boolean);
    expect(selectors.length).toBeGreaterThan(0);
    for (const sel of selectors) {
      expect(sel).toMatch(/^:root\[data-window-chrome="mac-vibrant"\]:has\(\[data-outl-region="sidebar"\]\)/);
    }
  });

  it("keeps the outline column on the opaque theme background", () => {
    expect(css).toMatch(
      /:root\[data-window-chrome="mac-vibrant"\]\s+\[data-outl-region="outline"\]\s*\{[^}]*background-color:\s*var\(--color-outl-bg\)/,
    );
  });

  it("tints the sidebar from a token, never a literal", () => {
    const sidebar = css.match(
      /:root\[data-window-chrome="mac-vibrant"\]\s+\[data-outl-region="sidebar"\]\s*\{([^}]*)\}/,
    );
    expect(sidebar?.[1]).toMatch(/color-mix\(in srgb, var\(--color-outl-bg\)/);
    expect(sidebar?.[1]).not.toMatch(/#[0-9a-f]{3,8}\b/i);
  });
});
