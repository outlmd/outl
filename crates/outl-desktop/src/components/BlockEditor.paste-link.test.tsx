import { afterEach, describe, expect, it, vi } from "vitest";

import { setAppState } from "../lib/store";
import {
  disposeEditing,
  flush,
  makeBlock,
  makeCb,
  mountEditing,
  pasteEvent,
} from "./test-helpers/block-editor";

/**
 * URL pasted over selected text becomes `[text](url)`.
 *
 * The rule is `outl_md::link_paste`, mirrored in `@outl/shared` and
 * pinned by `crates/outl-md/tests/link-paste-cases.json`; these tests
 * pin the wiring: it decides from `text/plain` before the `rich` route,
 * applies through the draft (#488), and every `null` falls through to
 * the pre-existing behaviour.
 */

vi.mock("@outl/shared/api/commands", () => ({
  openRef: vi.fn(),
  pluginList: vi.fn().mockResolvedValue([]),
  searchEmojis: vi.fn().mockResolvedValue([]),
  searchPages: vi.fn().mockResolvedValue([]),
  searchPersons: vi.fn().mockResolvedValue([]),
  listTemplates: vi.fn().mockResolvedValue([]),
}));
vi.mock("@outl/shared/plugins/transformer-registry", () => ({
  runTransform: vi.fn(),
  transformerFor: vi.fn(() => null),
}));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ readText: vi.fn() }));

afterEach(() => {
  disposeEditing();
  setAppState("caretIntent", null);
  document.body.innerHTML = "";
});

function escape(ta: HTMLTextAreaElement): void {
  ta.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "Escape",
      bubbles: true,
      cancelable: true,
    }),
  );
}

async function mountSelecting(text: string, from: number, to: number) {
  const cb = makeCb();
  const ta = mountEditing(makeBlock("blk-link", text), cb);
  await flush();
  ta.setSelectionRange(from, to);
  return { cb, ta };
}

describe("BlockEditor paste a URL over a selection", () => {
  it("wraps the selection as a link, parks the caret after it and commits it", async () => {
    const { cb, ta } = await mountSelecting("see docs", 4, 8);

    const ev = pasteEvent({ "text/plain": "https://x" });
    ta.dispatchEvent(ev);
    await flush();

    const linked = "see [docs](https://x)";
    expect(ev.defaultPrevented).toBe(true);
    expect(ta.value).toBe(linked);
    expect(ta.selectionStart).toBe(linked.length);
    expect(ta.selectionEnd).toBe(linked.length);
    expect(cb.onPasteMarkdown).not.toHaveBeenCalled();

    // #488: the draft carries the link, so Esc does not write the old text.
    escape(ta);
    await flush();
    expect(cb.onCommit).toHaveBeenCalledWith("blk-link", linked);
  });

  it("still links when the clipboard also carries text/html, without the rich route", async () => {
    const { cb, ta } = await mountSelecting("see docs", 4, 8);

    const ev = pasteEvent({
      "text/plain": "https://x",
      "text/html": '<a href="https://x">https://x</a>',
    });
    ta.dispatchEvent(ev);
    await flush();

    expect(ev.defaultPrevented).toBe(true);
    expect(ta.value).toBe("see [docs](https://x)");
    expect(cb.onPasteMarkdown).not.toHaveBeenCalled();
  });

  it("leaves a collapsed caret to the native paste", async () => {
    const { cb, ta } = await mountSelecting("see docs", 8, 8);

    const ev = pasteEvent({ "text/plain": "https://x" });
    ta.dispatchEvent(ev);
    await flush();

    expect(ev.defaultPrevented).toBe(false);
    expect(ta.value).toBe("see docs");
    expect(cb.onPasteMarkdown).not.toHaveBeenCalled();
  });

  it("leaves a paste inside a code fence literal", async () => {
    const text = "```js\nconst a = 1;\n```";
    const { cb, ta } = await mountSelecting(text, 6, 11);

    const ev = pasteEvent({ "text/plain": "https://x" });
    ta.dispatchEvent(ev);
    await flush();

    expect(ev.defaultPrevented).toBe(false);
    expect(ta.value).toBe(text);
    expect(cb.onPasteMarkdown).not.toHaveBeenCalled();
  });

  it("does not nest a link over a selection that already holds one", async () => {
    const text = "see [a](b) here";
    const { cb, ta } = await mountSelecting(text, 4, 10);

    const ev = pasteEvent({ "text/plain": "https://x" });
    ta.dispatchEvent(ev);
    await flush();

    expect(ev.defaultPrevented).toBe(false);
    expect(ta.value).toBe(text);
    expect(cb.onPasteMarkdown).not.toHaveBeenCalled();
  });

  it("keeps the current routing for a non-URL pasted over a selection", async () => {
    const { cb, ta } = await mountSelecting("see docs", 4, 8);

    const ev = pasteEvent({ "text/plain": "- a\n- b" });
    ta.dispatchEvent(ev);
    await flush();

    expect(ev.defaultPrevented).toBe(true);
    expect(cb.onPasteMarkdown).toHaveBeenCalledWith(
      "blk-link",
      expect.any(Number),
      "- a\n- b",
      "see docs",
    );
    expect(ta.value).toBe("see docs");
  });
});
