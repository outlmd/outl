import { afterEach, describe, expect, it, vi } from "vitest";

import {
  disposeEditing,
  makeBlock,
  makeCb,
  mountEditing,
} from "./test-helpers/block-editor";
import { appState, setAppState } from "../lib/store";
import { REFOCUS_DEADLINE_MS } from "./block-blur";

/**
 * A blur nobody in outl asked for is not the user leaving the block.
 *
 * Measured against LanguageTool for Desktop on macOS: clicking a
 * suggestion in its card blurs the textarea through the Accessibility
 * API while the window keeps focus (`hasFocus()` true, `relatedTarget`
 * null, no click or key in the page), puts focus back about 1 ms later,
 * then types the correction as a key event. The blur used to commit and
 * leave edit mode, so the textarea was gone by the time the text came.
 * Cmd+Tab is the other external blur: there the window loses focus.
 */

async function settle() {
  await Promise.resolve();
  await Promise.resolve();
}

function typeInto(ta: HTMLTextAreaElement, value: string) {
  ta.value = value;
  ta.dispatchEvent(new Event("input", { bubbles: true }));
}

/** A real blur when nothing names a target, so `activeElement` moves too. */
function blur(ta: HTMLTextAreaElement, relatedTarget: Element | null = null) {
  if (relatedTarget) {
    ta.dispatchEvent(new FocusEvent("blur", { relatedTarget }));
    return;
  }
  ta.focus();
  ta.blur();
}

function mount(id: string, text: string, onSaveDraft = vi.fn().mockResolvedValue(undefined)) {
  const cb = makeCb({ onSaveDraft });
  const block = makeBlock(id, text);
  setAppState("editingBlockId", block.id);
  const ta = mountEditing(block, cb);
  return { cb, ta, onSaveDraft };
}

afterEach(async () => {
  vi.useRealTimers();
  // Let a previous test's input task end before the next one blurs.
  await new Promise((r) => setTimeout(r, 0));
  disposeEditing();
  vi.useRealTimers();
  vi.restoreAllMocks();
  setAppState("editingBlockId", null);
  document.body.innerHTML = "";
});

describe("BlockRow — a blur nobody in outl asked for", () => {
  it("saves the draft and stays in the block when an assistant takes focus", async () => {
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const { cb, ta, onSaveDraft } = mount("blk-lt", "ele vai ir amanha");

    typeInto(ta, "ele vai ir amanhã");
    blur(ta);
    await settle();

    expect(onSaveDraft).toHaveBeenCalledWith("blk-lt", "ele vai ir amanhã");
    expect(cb.onCommit, "a commit leaves edit mode").not.toHaveBeenCalled();
    expect(appState.editingBlockId).toBe("blk-lt");
    expect(ta.isConnected, "the field the correction is typed into must survive").toBe(true);
  });

  it("saves the draft and stays in the block when the window loses focus", async () => {
    // Cmd+Tab. A key was pressed, but in another app's turn: the window
    // is what lost focus, so recent input does not make it a leave.
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    const { cb, ta, onSaveDraft } = mount("blk-tab", "before");

    typeInto(ta, "after");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", metaKey: true }));
    blur(ta);
    await settle();

    expect(onSaveDraft).toHaveBeenCalledWith("blk-tab", "after");
    expect(cb.onCommit).not.toHaveBeenCalled();
  });

  it("writes nothing when the draft is unchanged", async () => {
    // The ghost-op rule (#213) holds on this path too.
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    const { cb, ta, onSaveDraft } = mount("blk-idle", "unchanged");

    blur(ta);
    await settle();

    expect(onSaveDraft).not.toHaveBeenCalled();
    expect(cb.onCommit).not.toHaveBeenCalled();
    expect(appState.editingBlockId).toBe("blk-idle");
  });

  it("ends the edit when focus does not come back in time", async () => {
    // The net under a misread blur: an editor left open with the focus
    // somewhere else would send Normal-mode keys to a block in Insert.
    vi.useFakeTimers();
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const { cb, ta } = mount("blk-stray", "before");
    await settle(); // the editor's mount-time focus lands first, as in the app

    typeInto(ta, "after");
    blur(ta);
    await settle();
    expect(cb.onCommit).not.toHaveBeenCalled();

    vi.advanceTimersByTime(REFOCUS_DEADLINE_MS);
    await settle();
    expect(cb.onCommit).toHaveBeenCalledWith("blk-stray", "after");
  });

  it("keeps the edit open when focus comes back in time", async () => {
    vi.useFakeTimers();
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const { cb, ta } = mount("blk-back", "before");

    typeInto(ta, "after");
    blur(ta);
    ta.focus();
    vi.advanceTimersByTime(REFOCUS_DEADLINE_MS);
    await settle();

    expect(cb.onCommit).not.toHaveBeenCalled();
    expect(appState.editingBlockId).toBe("blk-back");
  });

  it("falls back to the commit when the host cannot save without leaving", async () => {
    // A backlink row omits `onSaveDraft`: the old answer, which still saves.
    vi.spyOn(document, "hasFocus").mockReturnValue(false);
    const cb = makeCb();
    const block = makeBlock("blk-host", "before");
    setAppState("editingBlockId", block.id);
    const ta = mountEditing(block, cb);

    typeInto(ta, "after");
    blur(ta);
    await settle();

    expect(cb.onCommit).toHaveBeenCalledWith("blk-host", "after");
  });
});

describe("BlockRow — a blur the user caused still leaves", () => {
  it("commits on a click elsewhere in the page", async () => {
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const { cb, ta, onSaveDraft } = mount("blk-click", "before");

    typeInto(ta, "after");
    document.body.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    blur(ta);
    await settle();

    expect(cb.onCommit).toHaveBeenCalledWith("blk-click", "after");
    expect(onSaveDraft).not.toHaveBeenCalled();
  });

  it("commits on Esc, which blurs from inside its own keydown", async () => {
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const { cb, ta, onSaveDraft } = mount("blk-esc", "before");

    typeInto(ta, "after");
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    blur(ta);
    await settle();

    expect(cb.onCommit).toHaveBeenCalledWith("blk-esc", "after");
    expect(onSaveDraft).not.toHaveBeenCalled();
  });

  it("commits when focus moves to another element", async () => {
    // A focus outl moved somewhere names where it went.
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const { cb, ta, onSaveDraft } = mount("blk-move", "before");
    const other = document.createElement("input");
    document.body.appendChild(other);

    typeInto(ta, "after");
    blur(ta, other);
    await settle();

    expect(cb.onCommit).toHaveBeenCalledWith("blk-move", "after");
    expect(onSaveDraft).not.toHaveBeenCalled();
  });
});
