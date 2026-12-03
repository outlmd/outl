/**
 * The long-press menu drawn by the OS: iOS's context menu, Android's
 * popup menu. JS owns the rows (ids, labels, what they do); native only
 * presents them and answers with the id picked, or `null`.
 *
 * What these pin: the order and sections both platforms receive, that a
 * pick runs the row synchronously (inside native's reply, where iOS
 * still counts it as the user's gesture and lets the keyboard come up),
 * that every way of not having a native menu answers `false`, so the
 * caller falls back to the HTML sheet instead of opening nothing, and
 * how iOS's own long-press asks the page for the rows of what it held.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  answerNativeMenuRequest,
  installNativeContextMenu,
  layoutNativeMenu,
  nativeMenuInteraction,
  flushNativeMenuTargets,
  openNativeMenu,
  registerNativeMenuTarget,
  resetNativeMenu,
  setNativeMenuBackend,
  type NativeMenuBackend,
  type NativeMenuRow,
} from "./native-menu";

type Win = Window & {
  webkit?: { messageHandlers?: Record<string, { postMessage?: (m: unknown) => void }> };
  OutlContextMenu?: { post?: (json: string) => void };
  __outlApplyContextMenu?: (raw: unknown) => void;
  __outlContextMenu?: unknown;
  __outlContextMenuRows?: (id: number, x?: number, y?: number) => string | null;
};
const win = () => window as unknown as Win;

function row(id: string, destructive = false): NativeMenuRow {
  return { id, label: id.toUpperCase(), destructive, onSelect: vi.fn() };
}

afterEach(() => {
  setNativeMenuBackend(null);
  resetNativeMenu();
  delete win().webkit;
  delete win().OutlContextMenu;
  delete win().__outlApplyContextMenu;
  delete win().__outlContextMenu;
  delete win().__outlContextMenuRows;
  document.body.innerHTML = "";
});

const entry = (
  id: string,
  label: string,
  section: string,
  symbol: string | null,
  destructive = false,
) => ({ id, label, destructive, section, symbol });

describe("layoutNativeMenu", () => {
  it("keeps the caller's order and puts destructive rows last", () => {
    const entries = layoutNativeMenu([row("a"), row("wipe", true), row("b")]);
    expect(entries).toEqual([
      entry("a", "A", "other", null),
      entry("b", "B", "other", null),
      entry("wipe", "WIPE", "danger", null, true),
    ]);
  });

  it("draws a shared action in its shared section, with its glyph", () => {
    const entries = layoutNativeMenu([
      row("delete", true),
      row("indent"),
      { ...row("runCode"), section: "mark", symbol: "play.fill" },
    ]);
    expect(entries).toEqual([
      entry("runCode", "RUNCODE", "mark", "play.fill"),
      entry("indent", "INDENT", "structure", "increase.indent"),
      entry("delete", "DELETE", "danger", "trash", true),
    ]);
  });
});

describe("openNativeMenu with a backend", () => {
  let picked: ((id: string | null) => void) | null;
  const accepting: NativeMenuBackend = {
    open: (_entries, _anchor, done) => {
      picked = done;
      return true;
    },
  };
  beforeEach(() => {
    picked = null;
  });

  it("is false with nothing to show, and asks no one", () => {
    const open = vi.fn(() => true);
    setNativeMenuBackend({ open });
    expect(openNativeMenu([])).toBe(false);
    expect(open).not.toHaveBeenCalled();
  });

  it("runs the picked row synchronously, inside native's answer", () => {
    setNativeMenuBackend(accepting);
    const a = row("a");
    const b = row("b");
    expect(openNativeMenu([a, b])).toBe(true);
    picked!("b");
    expect(b.onSelect).toHaveBeenCalledOnce();
    expect(a.onSelect).not.toHaveBeenCalled();
  });

  it("calls onCancel when the sheet is dismissed", () => {
    setNativeMenuBackend(accepting);
    const onCancel = vi.fn();
    const a = row("a");
    openNativeMenu([a], { onCancel });
    picked!(null);
    expect(onCancel).toHaveBeenCalledOnce();
    expect(a.onSelect).not.toHaveBeenCalled();
  });

  it("treats an id it never sent as a cancel", () => {
    setNativeMenuBackend(accepting);
    const onCancel = vi.fn();
    openNativeMenu([row("a")], { onCancel });
    picked!("nope");
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("still runs a pick that lands after the dismissal", () => {
    // UIKit may report the menu ending before it calls the chosen
    // action, so a cancel is not final: the row the user tapped runs.
    setNativeMenuBackend(accepting);
    const a = row("a");
    const onCancel = vi.fn();
    openNativeMenu([a], { onCancel });
    picked!(null);
    picked!("a");
    picked!(null);
    picked!("a");
    expect(onCancel).toHaveBeenCalledOnce();
    expect(a.onSelect).toHaveBeenCalledOnce();
  });

  it("answers once, whatever native does after", () => {
    setNativeMenuBackend(accepting);
    const a = row("a");
    const onCancel = vi.fn();
    openNativeMenu([a], { onCancel });
    picked!("a");
    picked!(null);
    picked!("a");
    expect(a.onSelect).toHaveBeenCalledOnce();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("is false when the backend has no menu here", () => {
    setNativeMenuBackend({ open: () => false });
    expect(openNativeMenu([row("a")])).toBe(false);
  });

  it("is false when the backend throws", () => {
    setNativeMenuBackend({
      open: () => {
        throw new Error("bridge gone");
      },
    });
    expect(openNativeMenu([row("a")])).toBe(false);
  });

  it("passes the anchor through", () => {
    const open = vi.fn(() => true);
    setNativeMenuBackend({ open });
    const anchor = { x: 1, y: 2, width: 3, height: 4 };
    openNativeMenu([row("a")], { anchor });
    expect(open).toHaveBeenCalledWith(expect.any(Array), anchor, expect.any(Function));
  });

  it("hands the backend the rows in sections", () => {
    const open = vi.fn<NativeMenuBackend["open"]>(() => true);
    setNativeMenuBackend({ open });
    openNativeMenu([row("delete", true), row("copy"), row("copyBlock"), row("toggleTodo")]);
    expect(open.mock.calls[0][0]).toEqual([
      { section: "mark", items: [entry("toggleTodo", "TOGGLETODO", "mark", "checkmark.circle")] },
      {
        section: "clipboard",
        items: [
          {
            label: "Copy",
            symbol: "doc.on.doc",
            children: [
              entry("copy", "COPY", "clipboard", "doc.plaintext"),
              entry("copyBlock", "COPYBLOCK", "clipboard", "doc.on.doc"),
            ],
          },
        ],
      },
      { section: "danger", items: [entry("delete", "DELETE", "danger", "trash", true)] },
    ]);
  });
});

describe("the bridge backend (the default)", () => {
  it("is false in a browser, where there is no native side", () => {
    expect(openNativeMenu([row("a")])).toBe(false);
  });

  it("posts the rows and the anchor to iOS and runs the row it answers with", () => {
    const postMessage = vi.fn();
    win().webkit = { messageHandlers: { outlContextMenu: { postMessage } } };
    const a = row("a");
    const del = row("delete", true);
    expect(
      openNativeMenu([del, a], { anchor: { x: 10, y: 20, width: 5, height: 6 } }),
    ).toBe(true);

    const sent = postMessage.mock.calls[0][0] as {
      token: number;
      entries: unknown;
      anchor: unknown;
    };
    expect(sent.entries).toEqual([
      entry("a", "A", "other", null),
      entry("delete", "DELETE", "danger", "trash", true),
    ]);
    // Document coordinates: the page does not scroll, so these are the
    // client rect as given.
    expect(sent.anchor).toEqual({ x: 10, y: 20, width: 5, height: 6 });

    win().__outlApplyContextMenu!({ token: sent.token, id: "delete" });
    expect(del.onSelect).toHaveBeenCalledOnce();
  });

  it("takes Android's answer as a JSON string", () => {
    const post = vi.fn();
    win().OutlContextMenu = { post };
    const a = row("a");
    openNativeMenu([a]);
    const sent = JSON.parse(post.mock.calls[0][0] as string) as { token: number };
    win().__outlApplyContextMenu!(JSON.stringify({ token: sent.token, id: "a" }));
    expect(a.onSelect).toHaveBeenCalledOnce();
  });

  it("ignores an answer for a menu that is no longer the open one", () => {
    const postMessage = vi.fn();
    win().webkit = { messageHandlers: { outlContextMenu: { postMessage } } };
    const first = row("a");
    const firstCancel = vi.fn();
    openNativeMenu([first], { onCancel: firstCancel });
    const firstToken = (postMessage.mock.calls[0][0] as { token: number }).token;
    const second = row("a");
    openNativeMenu([second]);
    // Opening the second one settles the first as cancelled.
    expect(firstCancel).toHaveBeenCalledOnce();
    win().__outlApplyContextMenu!({ token: firstToken, id: "a" });
    expect(first.onSelect).not.toHaveBeenCalled();
    expect(second.onSelect).not.toHaveBeenCalled();
  });

  it("survives a malformed answer", () => {
    const postMessage = vi.fn();
    win().webkit = { messageHandlers: { outlContextMenu: { postMessage } } };
    openNativeMenu([row("a")]);
    expect(() => win().__outlApplyContextMenu!("{not json")).not.toThrow();
    expect(() => win().__outlApplyContextMenu!(null)).not.toThrow();
  });
});

describe("iOS's own long-press (the native interaction)", () => {
  function announce() {
    const postMessage = vi.fn();
    win().webkit = { messageHandlers: { outlContextMenu: { postMessage } } };
    installNativeContextMenu();
    // Native answers the boot handshake with a push.
    win().__outlApplyContextMenu!({ interaction: true });
    return postMessage;
  }

  function el(rect = { left: 10, top: 20, width: 300, height: 40 }): Element {
    const node = document.createElement("div");
    node.getBoundingClientRect = () =>
      ({ ...rect, right: rect.left + rect.width, bottom: rect.top + rect.height }) as DOMRect;
    return node;
  }

  it("is off until native announces it, and off for an old shell", () => {
    const postMessage = vi.fn();
    win().webkit = { messageHandlers: { outlContextMenu: { postMessage } } };
    installNativeContextMenu();
    // The boot handshake asks; an old shell never answers it.
    expect(postMessage).toHaveBeenCalledWith(null);
    expect(nativeMenuInteraction()).toBe(false);
    win().__outlApplyContextMenu!({ interaction: true });
    expect(nativeMenuInteraction()).toBe(true);
  });

  it("takes an announcement that landed before the page booted", () => {
    win().__outlContextMenu = { interaction: true };
    installNativeContextMenu();
    expect(nativeMenuInteraction()).toBe(true);
  });

  function attached(rect?: { left: number; top: number; width: number; height: number }) {
    const node = el(rect);
    document.body.appendChild(node);
    return node;
  }

  type Published = { targets: { id: number; kind: string; x: number; y: number; width: number; height: number }[] };
  const published = (postMessage: ReturnType<typeof vi.fn>) =>
    postMessage.mock.calls
      .map((c) => c[0] as Published | null)
      .filter((m): m is Published => !!m && "targets" in m)
      .at(-1);

  it("tells native where every target is, in document px, once the layout settles", () => {
    vi.useFakeTimers();
    try {
      const postMessage = announce();
      registerNativeMenuTarget("block", attached(), { open: () => {} });
      expect(published(postMessage)).toBeUndefined();
      vi.advanceTimersByTime(100);
      expect(published(postMessage)!.targets).toEqual([
        { id: expect.any(Number), kind: "block", x: 10, y: 20, width: 300, height: 40 },
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("publishes nothing without the interaction (a browser, Android, an old shell)", () => {
    const postMessage = vi.fn();
    win().webkit = { messageHandlers: { outlContextMenu: { postMessage } } };
    installNativeContextMenu();
    registerNativeMenuTarget("block", attached(), { open: () => {} });
    flushNativeMenuTargets();
    expect(published(postMessage)).toBeUndefined();
  });

  it("leaves out a disabled target, so its text field keeps WebKit's hold", () => {
    const postMessage = announce();
    let editing = false;
    registerNativeMenuTarget("block", attached(), { open: () => {}, disabled: () => editing });
    flushNativeMenuTargets();
    expect(published(postMessage)!.targets).toHaveLength(1);
    editing = true;
    flushNativeMenuTargets();
    expect(published(postMessage)!.targets).toEqual([]);
  });

  it("leaves out a target off screen or clipped away by its scroller", () => {
    const postMessage = announce();
    registerNativeMenuTarget("block", attached({ left: 0, top: 5000, width: 100, height: 40 }), {
      open: () => {},
    });
    const scroller = el({ left: 0, top: 100, width: 400, height: 200 });
    scroller.className = "ios-scroll";
    document.body.appendChild(scroller);
    const clipped = el({ left: 0, top: 80, width: 400, height: 40 });
    scroller.appendChild(clipped);
    registerNativeMenuTarget("page", clipped, { open: () => {} });
    flushNativeMenuTargets();
    // Only the part below the scroller's top edge can be held.
    expect(published(postMessage)!.targets).toEqual([
      { id: expect.any(Number), kind: "page", x: 0, y: 100, width: 400, height: 20 },
    ]);
  });

  it("drops a disposed target and posts only when something moved", () => {
    const postMessage = announce();
    const dispose = registerNativeMenuTarget("block", attached(), { open: () => {} });
    flushNativeMenuTargets();
    const posts = postMessage.mock.calls.length;
    flushNativeMenuTargets();
    expect(postMessage.mock.calls.length).toBe(posts);
    dispose();
    flushNativeMenuTargets();
    expect(published(postMessage)!.targets).toEqual([]);
  });

  it("answers native's request with the rows the target opens, and draws no sheet", () => {
    const postMessage = announce();
    const a = row("toggleTodo");
    const del = row("delete", true);
    const onCancel = vi.fn();
    const opened = vi.fn();
    const presented: boolean[] = [];
    const open = vi.fn(() => {
      presented.push(openNativeMenu([del, a], { onCancel }));
    });
    registerNativeMenuTarget("block", attached(), { open, opened });
    flushNativeMenuTargets();
    const target = published(postMessage)!.targets[0].id;

    const reply = JSON.parse(win().__outlContextMenuRows!(target)!) as {
      token: number;
      sections: { section: string }[];
    };
    expect(open).toHaveBeenCalledOnce();
    // The caller was told native has it, so its HTML sheet stays shut.
    expect(presented).toEqual([true]);
    // The click the hold leaves behind is the recogniser's to eat.
    expect(opened).toHaveBeenCalledOnce();
    expect(reply.sections.map((s) => s.section)).toEqual(["mark", "danger"]);
    // Nothing was posted for it: iOS asked, iOS has the answer.
    expect(postMessage.mock.calls.some((c) => c[0] && (c[0] as object).hasOwnProperty("entries"))).toBe(false);

    win().__outlApplyContextMenu!({ token: reply.token, id: "delete" });
    expect(del.onSelect).toHaveBeenCalledOnce();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("answers null for an unknown target, or one that opened nothing", () => {
    const postMessage = announce();
    const opened = vi.fn();
    const open = vi.fn(() => false);
    registerNativeMenuTarget("backlink", attached(), { open, opened });
    flushNativeMenuTargets();
    const target = published(postMessage)!.targets[0].id;
    expect(answerNativeMenuRequest(-1)).toBeNull();
    expect(answerNativeMenuRequest(target)).toBeNull();
    expect(open).toHaveBeenCalledOnce();
    expect(opened).not.toHaveBeenCalled();
  });

  it("answers null for a target disposed mid-hold (a row re-keyed by a peer edit)", () => {
    const postMessage = announce();
    const open = vi.fn(() => void openNativeMenu([row("indent")]));
    const dispose = registerNativeMenuTarget("backlink", attached(), { open });
    flushNativeMenuTargets();
    const target = published(postMessage)!.targets[0].id;
    dispose();
    expect(answerNativeMenuRequest(target)).toBeNull();
    expect(open).not.toHaveBeenCalled();
  });

  it("answers null for a target that became disabled after the list was sent", () => {
    const postMessage = announce();
    let editing = false;
    const open = vi.fn(() => void openNativeMenu([row("indent")]));
    registerNativeMenuTarget("block", attached(), { open, disabled: () => editing });
    flushNativeMenuTargets();
    const target = published(postMessage)!.targets[0].id;
    editing = true;
    expect(answerNativeMenuRequest(target)).toBeNull();
    expect(open).not.toHaveBeenCalled();
  });

  describe("with a hit test (WebKit)", () => {
    let hit: Element | null = null;
    beforeEach(() => {
      hit = null;
      document.elementFromPoint = vi.fn(() => hit);
    });
    afterEach(() => {
      delete (document as { elementFromPoint?: unknown }).elementFromPoint;
    });

    it("opens the target under the held point, whatever id the stale list named", () => {
      announce();
      const openA = vi.fn(() => void openNativeMenu([row("indent")]));
      const openB = vi.fn(() => void openNativeMenu([row("outdent")]));
      registerNativeMenuTarget("block", attached(), { open: openA });
      const b = attached();
      const child = document.createElement("span");
      b.appendChild(child);
      registerNativeMenuTarget("block", b, { open: openB });
      hit = child;
      expect(answerNativeMenuRequest(1, 15, 25)).not.toBeNull();
      expect(openB).toHaveBeenCalledOnce();
      expect(openA).not.toHaveBeenCalled();
    });

    it("answers null when something else is under the point (a sheet over the row)", () => {
      announce();
      const open = vi.fn(() => void openNativeMenu([row("indent")]));
      registerNativeMenuTarget("block", attached(), { open });
      hit = attached();
      expect(answerNativeMenuRequest(1, 15, 25)).toBeNull();
      expect(open).not.toHaveBeenCalled();
    });

    it("does not list a row covered by a sheet", () => {
      const postMessage = announce();
      registerNativeMenuTarget("block", attached(), { open: () => {} });
      hit = attached();
      flushNativeMenuTargets();
      expect(published(postMessage)!.targets).toEqual([]);
    });
  });

  it("closes the menu before it, so the same menu can open again", () => {
    const postMessage = announce();
    const onCancel = vi.fn();
    const open = () => void openNativeMenu([row("indent")], { onCancel });
    registerNativeMenuTarget("block", attached(), { open });
    flushNativeMenuTargets();
    const target = published(postMessage)!.targets[0].id;
    expect(answerNativeMenuRequest(target)).not.toBeNull();
    // Native never said how the first one ended.
    expect(answerNativeMenuRequest(target)).not.toBeNull();
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("draws the HTML sheet for a menu opened outside native's request", () => {
    announce();
    // The new shell draws no menu on request, so posting one would open
    // nothing at all.
    expect(openNativeMenu([row("a")])).toBe(false);
  });
});
