/**
 * The webview's own touch behaviour, turned off where the app owns the
 * gesture: the system callout everywhere but a field, `:active` press
 * states that iOS only paints when a touch listener exists, double-tap
 * zoom, link previews and the Android overscroll glow.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

import { installNativeTouch, isTextField } from "./native-touch";

const crate = join(__dirname, "..", "..");
const read = (...p: string[]) => readFileSync(join(crate, ...p), "utf8");

let uninstall: (() => void) | undefined;
afterEach(() => {
  uninstall?.();
  uninstall = undefined;
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

function node(html: string): Element {
  const host = document.createElement("div");
  host.innerHTML = html;
  document.body.appendChild(host);
  return host.firstElementChild!;
}

function contextmenuOn(target: Element): MouseEvent {
  const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
  target.dispatchEvent(e);
  return e;
}

describe("isTextField", () => {
  it.each([
    ["<textarea></textarea>"],
    ["<input />"],
    ['<div contenteditable="true"></div>'],
  ])("is true for %s", (html) => {
    expect(isTextField(node(html))).toBe(true);
  });

  it("is true for a node inside a contenteditable", () => {
    const host = node('<div contenteditable="true"><b>x</b></div>');
    expect(isTextField(host.querySelector("b"))).toBe(true);
  });

  it.each([["<div></div>"], ["<button></button>"], ['<div contenteditable="false"></div>']])(
    "is false for %s",
    (html) => {
      expect(isTextField(node(html))).toBe(false);
    },
  );

  it("is false for nothing", () => {
    expect(isTextField(null)).toBe(false);
  });
});

describe("installNativeTouch", () => {
  it("refuses the system callout over chrome and read-only text", () => {
    uninstall = installNativeTouch(document);
    expect(contextmenuOn(node("<h1>Today</h1>")).defaultPrevented).toBe(true);
  });

  it("leaves the callout to a field, where it is select and Paste", () => {
    uninstall = installNativeTouch(document);
    expect(contextmenuOn(node("<textarea></textarea>")).defaultPrevented).toBe(false);
    expect(contextmenuOn(node("<input />")).defaultPrevented).toBe(false);
  });

  it("adds a passive touchstart listener so iOS paints :active", () => {
    const add = vi.spyOn(document, "addEventListener");
    uninstall = installNativeTouch(document);
    const call = add.mock.calls.find(([type]) => type === "touchstart");
    expect(call).toBeDefined();
    expect(call![2]).toMatchObject({ passive: true });
  });

  it("uninstalls both listeners", () => {
    const remove = vi.spyOn(document, "removeEventListener");
    installNativeTouch(document)();
    const types = remove.mock.calls.map(([type]) => type);
    expect(types).toContain("contextmenu");
    expect(types).toContain("touchstart");
    expect(contextmenuOn(node("<h1>Today</h1>")).defaultPrevented).toBe(false);
  });
});

describe("the shell's half", () => {
  it("kills double-tap zoom on the document", () => {
    const css = read("src", "styles.css");
    const html = css.match(/\nhtml \{[^}]*\}/)?.[0] ?? "";
    expect(html).toContain("touch-action: manipulation;");
  });

  it("carries no -webkit-overflow-scrolling: iOS 13 made it a no-op", () => {
    expect(read("src", "styles.css")).not.toMatch(/^\s*-webkit-overflow-scrolling\s*:/m);
  });

  it("carries no apple-mobile-web-app metas: this is not a home-screen web app", () => {
    expect(read("index.html")).not.toContain('<meta name="apple-mobile-web-app');
  });

  it("turns off WKWebView link previews on the main window", () => {
    const conf = JSON.parse(read("src-tauri", "tauri.conf.json"));
    const main = conf.app.windows.find((w: { label: string }) => w.label === "main");
    expect(main.allowLinkPreview).toBe(false);
  });

  it("turns off the Android overscroll glow on the root webview", () => {
    const kt = read(
      "src-tauri",
      "gen",
      "android",
      "app",
      "src",
      "main",
      "java",
      "app",
      "outl",
      "mobile_app",
      "MainActivity.kt",
    );
    expect(kt).toContain("overScrollMode = View.OVER_SCROLL_NEVER");
  });

  it("is installed at boot beside the safe area", () => {
    const index = read("src", "index.tsx");
    expect(index).toMatch(/installNativeTouch\(document\)/);
  });
});
