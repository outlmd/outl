import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, InlineToken } from "@outl/shared/api/types";
import { copyBlockEmbed, copyBlockRef } from "@outl/shared/api/commands";

import { setRangeMenuHandlers } from "../lib/block-menu";
import { copyBlockHandleToClipboard } from "../lib/clipboard-handlers";
import { answerConfirm, pendingConfirm, registerConfirmSurface } from "../lib/confirm";
import {
  setNativeMenuBackend,
  type NativeMenuEntry,
} from "../lib/native-menu";
import { appState, setAppState } from "../lib/store";
import { BlockRow, type BlockCallbacks } from "./BlockRow";

/**
 * The row's right-click menu, a native OS menu since the webview's own
 * one stopped being the fallback.
 *
 * The chord path is pinned by `clipboard-handlers.refer.test.ts`; this
 * is the other half of invariant 12's promise, because `support.rs`
 * says "the desktop performs this" without saying a user has to know a
 * chord to get at it.
 *
 * The OS menu cannot be opened from Vitest, so `setNativeMenuBackend`
 * records what would have been drawn and a case picks a row the way a
 * click would. The `cb` routes the block rows through the **real**
 * `copyBlockHandleToClipboard`, so a row is followed all the way to the
 * command and the clipboard.
 */

vi.mock("@outl/shared/api/commands", () => ({
  copyBlockEmbed: vi.fn(),
  copyBlockRef: vi.fn(),
  openRef: vi.fn(),
  pluginList: vi.fn().mockResolvedValue([]),
  searchEmojis: vi.fn().mockResolvedValue([]),
  searchPages: vi.fn().mockResolvedValue([]),
  searchPersons: vi.fn().mockResolvedValue([]),
  listTemplates: vi.fn().mockResolvedValue([]),
  readAssetDataUrl: vi.fn(),
}));
vi.mock("@outl/shared/plugins/transformer-registry", () => ({
  runTransform: vi.fn(),
  transformerFor: vi.fn(() => null),
}));
const writeText = vi.hoisted(() => vi.fn((_text: string) => Promise.resolve()));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({
  readText: vi.fn(),
  writeText,
}));

let dispose: (() => void) | undefined;
let opened: NativeMenuEntry[][] = [];

function makeBlock(id: string, tokens: InlineToken[] = [], children: BlockNode[] = []): BlockNode {
  return {
    id,
    text: "hello",
    todo: null,
    tokens,
    collapsed: false,
    properties: [],
    children,
  };
}

function makeCb(over: Partial<BlockCallbacks> = {}): BlockCallbacks {
  return {
    onStartEdit: vi.fn(),
    onCommit: vi.fn().mockResolvedValue(undefined),
    onEnter: vi.fn().mockResolvedValue(undefined),
    onCreateBefore: vi.fn().mockResolvedValue(undefined),
    resolveCaretExit: vi.fn().mockReturnValue(null),
    openCaretLanding: vi.fn(),
    onIndent: vi.fn().mockResolvedValue(undefined),
    onOutdent: vi.fn().mockResolvedValue(undefined),
    onMoveUp: vi.fn().mockResolvedValue(undefined),
    onMoveDown: vi.fn().mockResolvedValue(undefined),
    onDeleteEmpty: vi.fn().mockResolvedValue(undefined),
    onToggleTodo: vi.fn().mockResolvedValue(undefined),
    onToggleCollapsed: vi.fn().mockResolvedValue(undefined),
    onPasteMarkdown: vi.fn().mockResolvedValue(null),
    onPastePlain: vi.fn().mockResolvedValue(null),
    onRunCodeBlock: vi.fn().mockResolvedValue(undefined),
    onRunPluginCommand: vi.fn().mockResolvedValue(undefined),
    onRefClick: vi.fn(),
    onTagClick: vi.fn(),
    onOpenPage: vi.fn(),
    onFocusBlock: vi.fn(),
    onLinkClick: vi.fn(),
    // What `<OutlineView />` wires, helper included.
    onCopyBlockRef: (id) => {
      void copyBlockHandleToClipboard(copyBlockRef(id));
    },
    onCopyBlockEmbed: (id) => {
      void copyBlockHandleToClipboard(copyBlockEmbed(id));
    },
    ...over,
  };
}

function mount(
  cb: BlockCallbacks,
  block = makeBlock("blk-a"),
  visualSet: Set<string> | null = null,
): HTMLElement {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <BlockRow block={block} depth={0} editingId={null} visualSet={visualSet} cb={cb} />
    ),
    host,
  );
  return host;
}

function rowEl(host: HTMLElement, id = "blk-a"): HTMLElement {
  const el = host.querySelector<HTMLElement>(`[data-block-id="${id}"]`);
  if (!el) throw new Error("row not found");
  return el;
}

function bulletOf(host: HTMLElement): HTMLButtonElement {
  const el = host.querySelector<HTMLButtonElement>('button[aria-label="Zoom in on block"]');
  if (!el) throw new Error("bullet not found");
  return el;
}

function rightClick(el: Element): MouseEvent {
  const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 });
  el.dispatchEvent(e);
  return e;
}

const flush = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
};

/** The texts of the last menu drawn; predefined items by their name. */
function lastMenu(): string[] {
  const m = opened.at(-1);
  if (!m) return [];
  return m.map((e) => (e.kind === "item" ? e.text : e.item));
}

function pick(text: string) {
  const hit = opened.at(-1)?.find((e) => e.kind === "item" && e.text === text);
  if (!hit || hit.kind !== "item") throw new Error(`no row ${text} in ${lastMenu()}`);
  hit.action();
}

beforeEach(() => {
  vi.clearAllMocks();
  opened = [];
  setNativeMenuBackend({
    open: async (entries) => {
      opened.push(entries);
      return { close: async () => {} };
    },
  });
  setAppState({ selectedBlockId: null, visualAnchorId: null, mode: "vim-normal", lastError: null });
  window.getSelection()?.removeAllRanges();
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  setNativeMenuBackend(null);
  setRangeMenuHandlers(null);
  document.body.innerHTML = "";
});

describe("opening the menu", () => {
  it("right-clicking the bullet opens the block menu", async () => {
    const host = mount(makeCb());
    rightClick(bulletOf(host));
    await flush();
    expect(lastMenu()).toEqual(["Copy block ref", "Copy block embed"]);
  });

  it("right-clicking the row's text opens the same menu", async () => {
    const host = mount(makeCb(), makeBlock("blk-a", [{ kind: "plain", value: "hello" }]));
    const text = [...rowEl(host).querySelectorAll("span")].find((s) => s.textContent === "hello");
    if (!text) throw new Error("no text span");
    rightClick(text);
    await flush();
    expect(lastMenu()).toEqual(["Copy block ref", "Copy block embed"]);
  });

  it("never cancels the event itself: the guard is the only place that does", () => {
    const host = mount(makeCb());
    expect(rightClick(bulletOf(host)).defaultPrevented).toBe(false);
  });

  it("moves the selection cursor onto the block it was opened on", () => {
    const host = mount(makeCb());
    rightClick(bulletOf(host));
    expect(rowEl(host).getAttribute("data-selected")).toBe("true");
  });

  it("opens nothing when no row is offered", async () => {
    // A host that answers neither callback, a backlink row say.
    const host = mount(makeCb({ onCopyBlockRef: undefined, onCopyBlockEmbed: undefined }));
    rightClick(bulletOf(host));
    await flush();
    expect(opened).toHaveLength(0);
  });

  it("leaves the editing textarea to the webview's text menu", async () => {
    const host = mount(makeCb());
    const ta = document.createElement("textarea");
    rowEl(host).appendChild(ta);
    rightClick(ta);
    await flush();
    expect(opened).toHaveLength(0);
  });

  it("does not disturb the bullet's left click", () => {
    const cb = makeCb();
    const host = mount(cb);
    bulletOf(host).click();
    expect(cb.onFocusBlock).toHaveBeenCalledWith("blk-a");
    expect(opened).toHaveLength(0);
  });

  it("puts a refusal from the OS on the status line", async () => {
    setNativeMenuBackend({ open: () => Promise.reject(new Error("menu refused")) });
    const host = mount(makeCb());
    rightClick(bulletOf(host));
    await flush();
    expect(appState.lastError).toBe("menu refused");
  });
});

describe("the block rows", () => {
  it("'Copy block ref' copies `((blk-x))`", async () => {
    vi.mocked(copyBlockRef).mockResolvedValue("((blk-abc123))");
    const host = mount(makeCb());
    rightClick(bulletOf(host));
    await flush();
    pick("Copy block ref");
    await flush();
    expect(copyBlockRef).toHaveBeenCalledWith("blk-a");
    expect(copyBlockEmbed).not.toHaveBeenCalled();
    expect(writeText).toHaveBeenCalledWith("((blk-abc123))");
  });

  it("'Copy block embed' copies `!((blk-x))`, from the other command", async () => {
    vi.mocked(copyBlockEmbed).mockResolvedValue("!((blk-abc123))");
    const host = mount(makeCb());
    rightClick(bulletOf(host));
    await flush();
    pick("Copy block embed");
    await flush();
    expect(copyBlockEmbed).toHaveBeenCalledWith("blk-a");
    expect(writeText).toHaveBeenCalledWith("!((blk-abc123))");
  });

  it("leads with the OS Copy when text is selected", async () => {
    const host = mount(makeCb(), makeBlock("blk-a", [{ kind: "plain", value: "hello" }]));
    const range = document.createRange();
    range.selectNodeContents(rowEl(host));
    window.getSelection()?.addRange(range);
    rightClick(bulletOf(host));
    await flush();
    expect(lastMenu()).toEqual(["Copy", "Copy block ref", "Copy block embed"]);
  });
});

describe("inline targets", () => {
  const tokens: InlineToken[] = [
    { kind: "link", value: "docs", href: "https://outl.app" },
    { kind: "plain", value: " " },
    { kind: "ref", value: "Project X" },
    { kind: "plain", value: " " },
    { kind: "tag", value: "#idea" },
  ];

  function spanOf(host: HTMLElement, text: string): HTMLElement {
    const el = [...host.querySelectorAll<HTMLElement>("span")].find(
      (s) => s.textContent === text && s.children.length === 0,
    );
    if (!el) throw new Error(`no span ${text}`);
    return el;
  }

  it("a link offers Open link and Copy link address", async () => {
    const cb = makeCb();
    const host = mount(cb, makeBlock("blk-a", tokens));
    rightClick(spanOf(host, "docs"));
    await flush();
    expect(lastMenu()).toEqual(["Open link", "Copy link address"]);
    pick("Open link");
    expect(cb.onLinkClick).toHaveBeenCalledWith("https://outl.app");
    pick("Copy link address");
    await flush();
    expect(writeText).toHaveBeenCalledWith("https://outl.app");
  });

  it("a link in a host that keeps links inert offers only the copy", async () => {
    const host = mount(makeCb({ onLinkClick: undefined }), makeBlock("blk-a", tokens));
    // Inert links render as plain spans, without the click handler, but
    // still carry their address.
    rightClick(spanOf(host, "docs"));
    await flush();
    expect(lastMenu()).toEqual(["Copy link address"]);
  });

  it("a ref opens its page and copies `[[name]]`", async () => {
    const cb = makeCb();
    const host = mount(cb, makeBlock("blk-a", tokens));
    rightClick(spanOf(host, "Project X"));
    await flush();
    expect(lastMenu()).toEqual(["Open page", "Copy page ref"]);
    pick("Open page");
    expect(cb.onRefClick).toHaveBeenCalledWith("Project X");
    pick("Copy page ref");
    await flush();
    expect(writeText).toHaveBeenCalledWith("[[Project X]]");
  });

  it("a tag opens and copies itself", async () => {
    const cb = makeCb();
    const host = mount(cb, makeBlock("blk-a", tokens));
    rightClick(spanOf(host, "#idea"));
    await flush();
    expect(lastMenu()).toEqual(["Open tag", "Copy tag"]);
    pick("Open tag");
    expect(cb.onTagClick).toHaveBeenCalledWith("#idea");
    // The wire token's value carries the `#` (`InlineToken::Tag`), so the
    // copy pastes back as a tag, not as a bare word.
    pick("Copy tag");
    await flush();
    expect(writeText).toHaveBeenCalledWith("#idea");
  });
});

describe("the Visual range", () => {
  function inVisual(children: BlockNode[] = []) {
    const block = makeBlock("blk-a", [], children);
    setAppState({
      outline: [block],
      mode: "vim-visual",
      visualAnchorId: "blk-a",
      selectedBlockId: "blk-a",
    });
    return block;
  }

  it("offers Copy, Indent, Outdent and Delete, Delete last", async () => {
    setRangeMenuHandlers({
      YankRange: vi.fn(),
      IndentVisualRange: vi.fn(),
      OutdentVisualRange: vi.fn(),
      DeleteRange: vi.fn(),
    });
    const block = inVisual();
    const host = mount(makeCb(), block, new Set(["blk-a"]));
    rightClick(bulletOf(host));
    await flush();
    expect(lastMenu()).toEqual(["Copy", "Indent", "Outdent", "Separator", "Delete"]);
  });

  it("fires the same handlers the chords fire, and leaves the range alone", async () => {
    const h = {
      YankRange: vi.fn(),
      IndentVisualRange: vi.fn(),
      OutdentVisualRange: vi.fn(),
      DeleteRange: vi.fn(),
    };
    setRangeMenuHandlers(h);
    const block = inVisual();
    const host = mount(makeCb(), block, new Set(["blk-a"]));
    rightClick(bulletOf(host));
    await flush();
    pick("Copy");
    pick("Indent");
    pick("Outdent");
    pick("Delete");
    await flush();
    expect(h.YankRange).toHaveBeenCalledTimes(1);
    expect(h.IndentVisualRange).toHaveBeenCalledTimes(1);
    expect(h.OutdentVisualRange).toHaveBeenCalledTimes(1);
    expect(h.DeleteRange).toHaveBeenCalledTimes(1);
    expect(appState.mode).toBe("vim-visual");
  });

  it("asks before deleting a range that carries children", async () => {
    const del = vi.fn();
    setRangeMenuHandlers({ DeleteRange: del });
    const unregister = registerConfirmSurface();
    const block = inVisual([makeBlock("blk-child")]);
    const host = mount(makeCb(), block, new Set(["blk-a"]));
    rightClick(rowEl(host));
    await flush();
    pick("Delete");
    await flush();
    expect(pendingConfirm()?.label).toBe("Delete blocks");
    expect(del).not.toHaveBeenCalled();
    answerConfirm(false);
    await flush();
    expect(del).not.toHaveBeenCalled();
    unregister();
  });

  it("opens nothing before the shell registers its handlers", async () => {
    const block = inVisual();
    const host = mount(makeCb(), block, new Set(["blk-a"]));
    rightClick(bulletOf(host));
    await flush();
    expect(opened).toHaveLength(0);
  });
});
