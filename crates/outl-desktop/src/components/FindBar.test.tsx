/**
 * Find in page on the desktop: `Cmd+F` / `Ctrl+F` through the real
 * dispatcher, the preview, stepping, the three ways out, and a reload
 * under the open bar.
 *
 * The reload case is the one the TUI review found: a hit kept by
 * position names another block once the page changes, and `Enter` on it
 * unfolds that block's ancestors, a synced op nobody asked for.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Binding } from "../lib/api";
import type { BlockNode, PageMeta, PageView } from "@outl/shared/api/types";

vi.mock("../lib/api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/api")>();
  const f = (mods: number) => ({ mods, key: { kind: "Char", value: "f" } });
  // The catalog's two rows (`outl-shortcuts/src/defaults/find.rs`), both
  // `Global`: `ctrl_f_finds_in_page_from_every_mode` pins the Rust side.
  const bindings = [
    { chord: [f(real.MOD_META)], mode: "global", action: { kind: "FindInPage" }, description: "" },
    { chord: [f(real.MOD_CTRL)], mode: "global", action: { kind: "FindInPage" }, description: "" },
  ] as Binding[];
  return {
    ...real,
    listShortcutBindings: vi.fn(async () => bindings),
    // What makes `/find-in-page` a slash row: the catalog's command name.
    listActionSupport: vi.fn(async () => [
      {
        action: { kind: "FindInPage" },
        command: "find-in-page",
        tui: { kind: "full", why: null },
        desktop: { kind: "full", why: null },
        mobile: { kind: "missing", why: "" },
      },
    ]),
    pluginKeybindings: vi.fn(async () => []),
  };
});
vi.mock("@outl/shared/api/commands", () => ({
  unfoldAncestors: vi.fn(),
  runAutoRunBlocks: vi.fn(() => Promise.resolve({ ran: 0 })),
  resolveEmbeds: vi.fn(() => Promise.resolve([])),
  resolvePageEmbeds: vi.fn(() => Promise.resolve([])),
  listTemplates: vi.fn(() => Promise.resolve([])),
  pluginList: vi.fn(() => Promise.resolve([])),
  pluginRun: vi.fn(),
}));
vi.mock("../lib/keyboard-reach", () => ({ revealBlock: vi.fn() }));
vi.mock("../lib/find-paint", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/find-paint")>();
  return { ...real, browserHighlights: vi.fn(real.browserHighlights) };
});
vi.mock("../lib/handler-context", async (importOriginal) => {
  const real = await importOriginal<typeof import("../lib/handler-context")>();
  return { ...real, lookupBlock: vi.fn(real.lookupBlock) };
});
vi.mock("@outl/shared/find", async (importOriginal) => {
  const real = await importOriginal<typeof import("@outl/shared/find")>();
  return { ...real, findInBlocks: vi.fn(real.findInBlocks) };
});

import { unfoldAncestors } from "@outl/shared/api/commands";
import { findInBlocks } from "@outl/shared/find";
import { render } from "solid-js/web";

import { listShortcutBindings } from "../lib/api";
import { chromeHandlers } from "../lib/chrome-handlers";
import { browserHighlights, FIND_ALL } from "../lib/find-paint";
import { startBacklinkEdit } from "../lib/cursor-region";
import { findOrigin, openFind, resetFindSessionForTests } from "../lib/find-session";
import { lookupBlock } from "../lib/handler-context";
import { revealBlock } from "../lib/keyboard-reach";
import { paletteActions } from "../lib/palette-results";
import { installShortcuts, runNativeSlashCommand } from "../lib/shortcuts";
import { appState, landedMarks, setAppState, setOutline } from "../lib/store";
import { FindBar } from "./FindBar";

const PAGE: PageMeta = { id: "p1", slug: "topic", title: "topic", kind: "page" };

function b(id: string, text: string, children: BlockNode[] = [], collapsed = false): BlockNode {
  return { id, text, todo: null, tokens: [], collapsed, properties: [], children };
}

/** `c` is folded, so `d` is counted but not on screen. */
const page = (): BlockNode[] => [
  b("a", "alpha"),
  b("bb", "needle one"),
  b("c", "parent", [b("d", "needle folded")], true),
  b("e", "needle two"),
];

let dispose: (() => void) | undefined;

beforeEach(() => {
  setAppState({
    // A copy: a store write merges into the object it holds.
    page: { ...PAGE },
    selectedBlockId: "a",
    selectedBacklinkBlockId: null,
    editingBlockId: null,
    caretIntent: null,
    focusBlockId: null,
    lastError: null,
    mode: "normal",
    editingBacklink: null,
    backlinks: [],
  } as never);
  setOutline(page());
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <FindBar />, host);
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  resetFindSessionForTests();
  document.body.innerHTML = "";
  vi.clearAllMocks();
  vi.restoreAllMocks();
  setAppState({
    page: null,
    selectedBlockId: null,
    editingBlockId: null,
    editingBacklink: null,
    backlinks: [],
    focusBlockId: null,
  } as never);
  setOutline([]);
});

const tick = () => new Promise((r) => setTimeout(r, 0));
const input = () => document.querySelector<HTMLInputElement>('input[aria-label="Find in page"]');
const counter = () => document.querySelector("[data-testid='find-counter']")?.textContent ?? "";

async function open(): Promise<HTMLInputElement> {
  openFind();
  await tick();
  const el = input();
  if (!el) throw new Error("the bar did not open");
  return el;
}

function type(el: HTMLInputElement, text: string): void {
  el.value = text;
  el.dispatchEvent(new Event("input", { bubbles: true }));
}

function press(key: string, init: KeyboardEventInit = {}): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  (document.activeElement ?? document.body).dispatchEvent(e);
  return e;
}

describe("opening", () => {
  it("Cmd+F through the dispatcher opens the bar and keeps the key from the webview", async () => {
    const uninstall = await installShortcuts({ FindInPage: openFind });
    const e = press("f", { metaKey: true });
    await tick();
    uninstall();
    expect(e.defaultPrevented).toBe(true);
    expect(input()).not.toBeNull();
    expect(document.activeElement).toBe(input());
  });

  it("Ctrl+F from inside a block opens ours, not WebView2's find box", async () => {
    const uninstall = await installShortcuts({ FindInPage: openFind });
    const ta = document.createElement("textarea");
    document.body.appendChild(ta);
    ta.focus();
    const e = press("f", { ctrlKey: true });
    await tick();
    uninstall();
    expect(e.defaultPrevented).toBe(true);
    expect(input()).not.toBeNull();
  });

  it("a second Cmd+F inside the bar selects the query instead of reopening", async () => {
    const el = await open();
    type(el, "needle");
    const select = vi.spyOn(el, "select");
    const e = press("f", { metaKey: true });
    expect(e.defaultPrevented).toBe(true);
    expect(select).toHaveBeenCalled();
    expect(el.value).toBe("needle");
  });

  // The bar stops propagation, so the dispatcher never prevents the
  // default for it: only the bar's own `preventDefault` keeps WebView2's
  // find box from opening on Windows.
  it("Ctrl+F inside the bar is kept from the webview too", async () => {
    const el = await open();
    type(el, "needle");
    const select = vi.spyOn(el, "select");
    const e = press("f", { ctrlKey: true });
    expect(e.defaultPrevented).toBe(true);
    expect(select).toHaveBeenCalled();
  });

  it("does nothing while a modal is up, and still keeps the chord from the webview", async () => {
    const uninstall = await installShortcuts({ FindInPage: openFind });
    // `graphOpen` is open as a string or an object, never `true`.
    const modals = [
      ["pickerOpen", true], ["tasksOpen", true], ["settingsOpen", true],
      ["graphOpen", "global"], ["graphOpen", { focus: "a" }],
    ] as const;
    for (const [flag, on] of modals) {
      setAppState(flag, on as never);
      const e = press("f", { metaKey: true });
      await tick();
      setAppState(flag, false);
      expect(e.defaultPrevented, flag).toBe(true);
      expect(input(), flag).toBeNull();
      expect(findOrigin(), flag).toBeNull();
    }
    uninstall();
  });

  it("leaves Visual, whose toolbar sits where the bar goes", async () => {
    setAppState({ mode: "vim-visual", visualAnchorId: "a" } as never);
    await open();
    expect(appState.mode).not.toBe("vim-visual");
  });

  it("/find-in-page from inside a block opens the bar from that block and caret", async () => {
    const uninstall = await installShortcuts({ FindInPage: openFind });
    const ta = document.createElement("textarea");
    ta.value = "alpha";
    document.body.appendChild(ta);
    ta.focus();
    ta.setSelectionRange(3, 3);
    setAppState("editingBlockId", "a");
    expect(await runNativeSlashCommand("find-in-page")).toBe(true);
    await tick();
    uninstall();
    expect(input()).not.toBeNull();
    expect(findOrigin()?.editingBlockId).toBe("a");
    expect(findOrigin()?.caret).toBe(3);
  });

  it("the Cmd+K palette lists it and its row runs the same handler", async () => {
    const handlers = chromeHandlers({ deps: { setError: vi.fn() } } as never);
    const rows = paletteActions(await listShortcutBindings(), (k) => Boolean(handlers[k]));
    expect(rows.map((r) => r.action)).toContain("FindInPage");
    await handlers.FindInPage?.();
    await tick();
    expect(input()).not.toBeNull();
  });
});

describe("typing", () => {
  it("previews the first visible hit after the origin and counts the folded one", async () => {
    type(await open(), "needle");
    expect(appState.selectedBlockId).toBe("bb");
    expect(counter()).toBe("1/3 · 1 folded");
  });

  it("lands at or after the origin, not at the top", async () => {
    setAppState("selectedBlockId", "e");
    type(await open(), "needle");
    expect(appState.selectedBlockId).toBe("e");
    expect(counter()).toBe("3/3 · 1 folded");
  });

  it("says when nothing matches and leaves the selection at the origin", async () => {
    type(await open(), "zebra");
    expect(counter()).toBe("No matches");
    expect(appState.selectedBlockId).toBe("a");
  });

  it("writes nothing", async () => {
    const el = await open();
    for (const q of ["n", "ne", "needle", "needle f"]) type(el, q);
    press("ArrowDown");
    expect(unfoldAncestors).not.toHaveBeenCalled();
  });
});

describe("stepping", () => {
  it("↓ onto a folded hit counts it and leaves the selection at the origin", async () => {
    type(await open(), "needle");
    press("ArrowDown");
    expect(counter()).toBe("2/3 · 1 folded");
    expect(appState.selectedBlockId).toBe("a");
    press("ArrowDown");
    expect(appState.selectedBlockId).toBe("e");
  });

  it("F3 and Shift+F3 step too", async () => {
    type(await open(), "needle");
    press("F3");
    expect(counter()).toBe("2/3 · 1 folded");
    press("F3", { shiftKey: true });
    expect(counter()).toBe("1/3 · 1 folded");
  });

  it("wraps both ways", async () => {
    type(await open(), "needle");
    press("ArrowUp");
    expect(counter()).toBe("3/3 · 1 folded");
    press("ArrowDown");
    expect(counter()).toBe("1/3 · 1 folded");
  });

  it("keeps the arrows from the window dispatcher", async () => {
    const seen = vi.fn();
    window.addEventListener("keydown", seen);
    type(await open(), "needle");
    press("ArrowDown");
    press("Escape");
    window.removeEventListener("keydown", seen);
    expect(seen).not.toHaveBeenCalled();
  });
});

describe("closing", () => {
  it("Esc restores the selection and the scroll", async () => {
    const scroller = document.createElement("div");
    scroller.setAttribute("data-outl-scroller", "");
    document.body.appendChild(scroller);
    scroller.scrollTop = 120;
    type(await open(), "needle");
    expect(appState.selectedBlockId).toBe("bb");
    scroller.scrollTop = 0;
    press("Escape");
    await tick();
    expect(findOrigin()).toBeNull();
    expect(appState.selectedBlockId).toBe("a");
    expect(scroller.scrollTop).toBe(120);
  });

  it("Esc from Normal gives focus back to the outline", async () => {
    const region = document.createElement("div");
    region.setAttribute("data-outl-region", "outline");
    region.tabIndex = -1;
    document.body.appendChild(region);
    type(await open(), "needle");
    press("Escape");
    expect(document.activeElement).toBe(region);
  });

  it("Esc gives focus back to what had it, the sidebar after F6", async () => {
    const region = document.createElement("div");
    region.setAttribute("data-outl-region", "outline");
    region.tabIndex = -1;
    const sidebar = document.createElement("nav");
    sidebar.tabIndex = -1;
    document.body.append(region, sidebar);
    sidebar.focus();
    type(await open(), "needle");
    press("Escape");
    expect(document.activeElement).toBe(sidebar);
  });

  it("Esc puts the caret back in the block the bar was opened from", async () => {
    const ta = document.createElement("textarea");
    ta.value = "alpha";
    document.body.appendChild(ta);
    ta.focus();
    ta.setSelectionRange(3, 3);
    setAppState("editingBlockId", "a");
    const el = await open();
    setAppState("editingBlockId", null); // the editor's blur
    type(el, "needle");
    press("Escape");
    expect(appState.editingBlockId).toBe("a");
    expect(appState.caretIntent).toBe(3);
  });

  it("Esc while the blur's commit is in flight re-enters the editor once it lands", async () => {
    const ta = document.createElement("textarea");
    ta.value = "alpha!";
    document.body.appendChild(ta);
    ta.focus();
    ta.setSelectionRange(3, 3);
    setAppState("editingBlockId", "a");
    // The draft changed, so the blur's commit is a round trip and the
    // editor stays mounted until it resolves.
    const el = await open();
    type(el, "needle");
    press("Escape");
    setAppState("editingBlockId", null); // the commit lands, the row closes
    await tick();
    expect(appState.editingBlockId).toBe("a");
    expect(appState.caretIntent).toBe(3);
  });

  it("a commit that lands after the user opened another editor re-enters nothing", async () => {
    const ta = document.createElement("textarea");
    document.body.appendChild(ta);
    ta.focus();
    setAppState("editingBlockId", "a");
    type(await open(), "needle");
    press("Escape");
    setAppState("editingBlockId", "e"); // a click into another block
    setAppState("editingBlockId", null);
    await tick();
    expect(appState.editingBlockId).toBeNull();
  });

  it("Esc re-enters a backlink row's editor at its caret", async () => {
    setAppState({
      backlinksOpen: true,
      backlinks: [{ block_id: "x", source_block: b("x", "see topic") }],
    } as never);
    const ta = document.createElement("textarea");
    ta.value = "see topic";
    document.body.appendChild(ta);
    ta.focus();
    ta.setSelectionRange(2, 2);
    startBacklinkEdit({ pageId: "p9", blockId: "x" });
    const el = await open();
    setAppState("editingBacklink", null); // the editor's blur
    type(el, "needle");
    press("Escape");
    await tick();
    expect(appState.editingBacklink?.key).toBe("x");
    expect(appState.caretIntent).toBe(2);
  });

  it("Enter on a visible hit keeps it, centred, and writes nothing", async () => {
    type(await open(), "needle");
    press("Enter");
    await tick();
    expect(findOrigin()).toBeNull();
    expect(appState.selectedBlockId).toBe("bb");
    expect(landedMarks.isSaved("bb")).toBe(true);
    expect(revealBlock).toHaveBeenCalledWith("bb", "center");
    expect(unfoldAncestors).not.toHaveBeenCalled();
  });

  it("Enter on a folded hit unfolds it through the op path, then selects it", async () => {
    const unfolded = page();
    unfolded[2].collapsed = false;
    vi.mocked(unfoldAncestors).mockResolvedValue({
      page: PAGE,
      outline: unfolded,
      backlinks: [],
      backlinks_order: "newest",
    } as unknown as PageView);
    type(await open(), "needle");
    press("ArrowDown");
    press("Enter");
    await tick();
    expect(unfoldAncestors).toHaveBeenCalledTimes(1);
    expect(unfoldAncestors).toHaveBeenCalledWith("p1", "d");
    expect(appState.selectedBlockId).toBe("d");
  });

  it("an unfold the backend refuses restores the origin and says why", async () => {
    vi.mocked(unfoldAncestors).mockRejectedValue(new Error("block is not on this page"));
    type(await open(), "needle");
    press("ArrowDown");
    press("Enter");
    await tick();
    expect(appState.selectedBlockId).toBe("a");
    expect(appState.lastError).toBe("block is not on this page");
  });

  it("Enter with an empty query is Esc", async () => {
    await open();
    press("Enter");
    await tick();
    expect(findOrigin()).toBeNull();
    expect(appState.selectedBlockId).toBe("a");
  });

  it("a click away keeps the previewed hit", async () => {
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const el = await open();
    type(el, "needle");
    el.dispatchEvent(new FocusEvent("focusout", { bubbles: true, relatedTarget: null }));
    expect(findOrigin()).toBeNull();
    expect(appState.selectedBlockId).toBe("bb");
  });

  it("× keeps the previewed hit", async () => {
    type(await open(), "needle");
    document.querySelector<HTMLButtonElement>('button[aria-label="Close, staying on this match"]')?.click();
    expect(findOrigin()).toBeNull();
    expect(appState.selectedBlockId).toBe("bb");
  });

  it("a press on the bar's own counter does not take focus from the input", async () => {
    const el = await open();
    type(el, "needle");
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    document.querySelector("[data-testid='find-counter']")?.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(true);
    const inInput = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    el.dispatchEvent(inInput);
    expect(inInput.defaultPrevented).toBe(false);
  });

  it("switching apps does not close it", async () => {
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    const el = await open();
    el.dispatchEvent(new FocusEvent("focusout", { bubbles: true, relatedTarget: null }));
    expect(findOrigin()).not.toBeNull();
  });

  it("a reply that re-sends the same page keeps it open", async () => {
    type(await open(), "needle");
    setAppState({ page: { ...PAGE } }); // a fresh PageMeta, same id
    expect(findOrigin()).not.toBeNull();
  });

  it("another page closes it", async () => {
    type(await open(), "needle");
    setAppState("page", { ...PAGE, id: "p2" });
    expect(findOrigin()).toBeNull();
  });
});

describe("the page changing under the bar", () => {
  it("a reload re-matches, and Enter unfolds the block it names, not the old position", async () => {
    const unfold = vi.mocked(unfoldAncestors).mockRejectedValue(new Error("stop here"));
    type(await open(), "needle");
    press("ArrowDown"); // the folded `d`, index 1
    // A peer inserts a hit above: index 1 is now `bb`.
    setOutline([b("z", "needle zero"), ...page()]);
    expect(counter()).toBe("3/4 · 1 folded");
    press("Enter");
    await tick();
    expect(unfold).toHaveBeenCalledWith("p1", "d");
  });

  it("a hit the reload removed lands from the origin again", async () => {
    type(await open(), "needle");
    press("ArrowDown"); // `d`
    setOutline(page().filter((x) => x.id !== "c"));
    expect(counter()).toBe("1/2");
    expect(appState.selectedBlockId).toBe("bb");
  });

  it("a zoom re-scopes the search to the subtree", async () => {
    type(await open(), "needle");
    setAppState("focusBlockId", "c");
    expect(counter()).toBe("1/1");
    expect(appState.selectedBlockId).toBe("d");
  });

  // The declared difference from the TUI: there the zoom root is a row;
  // here it is the page heading, which no key selects.
  it("zoomed, the zoom root's own text is the heading and is not searched", async () => {
    setOutline([b("r", "needle root", [b("k", "needle kid")])]);
    setAppState({ focusBlockId: "r", selectedBlockId: "k" });
    type(await open(), "needle");
    expect(counter()).toBe("1/1");
  });
});

describe("cost (invariant 15)", () => {
  it("a step repaints the current hit, never every hit", async () => {
    const names: string[] = [];
    vi.mocked(browserHighlights).mockReturnValueOnce({
      set: (n) => void names.push(n),
      clear: () => {},
    });
    type(await open(), "needle");
    const all = () => names.filter((n) => n === FIND_ALL).length;
    const before = all();
    expect(before).toBeGreaterThan(0);
    press("ArrowDown");
    press("ArrowDown");
    expect(all()).toBe(before);
  });

  it("a query with no visible hit does not walk the outline per keystroke", async () => {
    setAppState("selectedBlockId", "e");
    const el = await open();
    const lookups = vi.mocked(lookupBlock);
    lookups.mockClear();
    for (const q of ["z", "ze", "zeb"]) type(el, q);
    expect(lookups).not.toHaveBeenCalled();
    // And the lookup it did make subscribed to no block.
    setAppState("outline", 0, "children", [b("x", "x")]);
    expect(lookups).not.toHaveBeenCalled();
  });

  it("one page walk per keystroke, none while the bar is closed", async () => {
    const walks = vi.mocked(findInBlocks);
    setOutline(page());
    expect(walks).not.toHaveBeenCalled();
    const el = await open();
    walks.mockClear();
    for (const q of ["n", "ne", "nee"]) type(el, q);
    expect(walks).toHaveBeenCalledTimes(3);
    press("ArrowDown");
    expect(walks).toHaveBeenCalledTimes(3);
    press("Escape");
    walks.mockClear();
    setOutline(page());
    expect(walks).not.toHaveBeenCalled();
  });
});
