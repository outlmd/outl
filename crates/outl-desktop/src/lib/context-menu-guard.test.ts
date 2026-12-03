import { afterEach, describe, expect, it, vi } from "vitest";

import { installContextMenuGuard, isTextFieldTarget } from "./context-menu-guard";
import { openNativeMenu, setNativeMenuBackend, type NativeMenuEntry } from "./native-menu";

/**
 * The guard is the **only** place in this client that cancels a
 * `contextmenu`. Components open their native menu and leave the event
 * alone, so one rule decides when the webview's own menu (Reload,
 * Inspect, Look Up) is allowed to show.
 */

let uninstall: (() => void) | undefined;

afterEach(() => {
  setNativeMenuBackend(null);
  window.getSelection()?.removeAllRanges();
  uninstall?.();
  uninstall = undefined;
  document.body.innerHTML = "";
});

function node(html: string): HTMLElement {
  const host = document.createElement("div");
  host.innerHTML = html;
  document.body.appendChild(host);
  return host.firstElementChild as HTMLElement;
}

function rightClick(el: Element, init: MouseEventInit = {}): MouseEvent {
  const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, ...init });
  el.dispatchEvent(e);
  return e;
}

describe("installContextMenuGuard", () => {
  it("keeps the webview's menu off chrome", () => {
    uninstall = installContextMenuGuard({ dev: false });
    expect(rightClick(node("<h1>Today</h1>")).defaultPrevented).toBe(true);
    expect(rightClick(node("<button>x</button>")).defaultPrevented).toBe(true);
  });

  it("leaves a text field its own menu (spelling, paste, look up)", () => {
    uninstall = installContextMenuGuard({ dev: false });
    expect(rightClick(node("<textarea></textarea>")).defaultPrevented).toBe(false);
    expect(rightClick(node("<input />")).defaultPrevented).toBe(false);
    const editable = node('<div contenteditable="true">x</div>');
    // happy-dom does not compute `isContentEditable` from the attribute.
    Object.defineProperty(editable, "isContentEditable", { value: true });
    expect(rightClick(editable).defaultPrevented).toBe(false);
  });

  it("still lets the app's own handler run", () => {
    uninstall = installContextMenuGuard({ dev: false });
    const el = node("<span>row</span>");
    const onMenu = vi.fn();
    el.addEventListener("contextmenu", onMenu);
    rightClick(el);
    expect(onMenu).toHaveBeenCalledTimes(1);
  });

  it("in a dev build, Alt+right-click reaches Inspect and nothing else", () => {
    uninstall = installContextMenuGuard({ dev: true });
    const el = node("<span>row</span>");
    const onMenu = vi.fn();
    el.addEventListener("contextmenu", onMenu);
    const e = rightClick(el, { altKey: true });
    expect(e.defaultPrevented).toBe(false);
    // The app's menu would pop up over the inspector's.
    expect(onMenu).not.toHaveBeenCalled();
    // A plain right-click in dev is still the app's.
    expect(rightClick(el).defaultPrevented).toBe(true);
  });

  it("does not release Inspect in a release build", () => {
    uninstall = installContextMenuGuard({ dev: false });
    expect(rightClick(node("<span>row</span>"), { altKey: true }).defaultPrevented).toBe(true);
  });

  it("stops guarding once uninstalled", () => {
    installContextMenuGuard({ dev: false })();
    expect(rightClick(node("<h1>Today</h1>")).defaultPrevented).toBe(false);
  });
});

describe("isTextFieldTarget", () => {
  it("names the fields and nothing else", () => {
    expect(isTextFieldTarget(node("<textarea></textarea>"))).toBe(true);
    expect(isTextFieldTarget(node("<input />"))).toBe(true);
    expect(isTextFieldTarget(node("<span>x</span>"))).toBe(false);
    expect(isTextFieldTarget(null)).toBe(false);
  });
});

describe("selected text with no app menu", () => {
  let built: NativeMenuEntry[][];

  function stubMenus() {
    built = [];
    setNativeMenuBackend({
      open: async (entries) => {
        built.push(entries);
        return { close: async () => {} };
      },
    });
  }

  function select(el: Element) {
    const range = document.createRange();
    range.selectNodeContents(el);
    window.getSelection()!.addRange(range);
  }

  const flush = () => new Promise((r) => setTimeout(r, 0));

  it("gets the OS Copy row, since the webview's menu is cancelled", async () => {
    stubMenus();
    uninstall = installContextMenuGuard({ dev: false });
    const msg = node('<p class="outl-selectable">disk full</p>');
    select(msg);
    rightClick(msg);
    await flush();
    expect(built).toEqual([[{ kind: "predefined", item: "Copy" }]]);
  });

  it("opens nothing over an app menu that already opened", async () => {
    stubMenus();
    uninstall = installContextMenuGuard({ dev: false });
    const row = node('<div class="outl-selectable">row</div>');
    row.addEventListener("contextmenu", () => void openNativeMenu([{ predefined: "Copy" }]));
    select(row);
    rightClick(row);
    await flush();
    expect(built).toHaveLength(1);
  });

  it("opens nothing with no selection, or outside selectable text", async () => {
    stubMenus();
    uninstall = installContextMenuGuard({ dev: false });
    rightClick(node('<p class="outl-selectable">x</p>'));
    const chrome = node("<h1>Today</h1>");
    select(node('<p class="outl-selectable">elsewhere</p>'));
    rightClick(chrome);
    await flush();
    expect(built).toEqual([]);
  });
});
