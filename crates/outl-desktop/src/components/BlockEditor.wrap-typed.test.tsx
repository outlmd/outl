/**
 * Typing a Markdown delimiter over a selection, driven through the
 * real editor's `beforeinput` handler.
 */
import { afterEach, describe, expect, it, vi } from "vitest";

import {
  disposeEditing,
  flush,
  makeBlock,
  makeCb,
  mountEditing,
} from "./test-helpers/block-editor";

vi.mock("@outl/shared/api/commands", () => ({
  searchBlocks: vi.fn().mockResolvedValue([]),
  searchEmojis: vi.fn().mockResolvedValue([]),
  searchPages: vi.fn().mockResolvedValue([{ slug: "p", title: "Some page" }]),
  searchPersons: vi.fn().mockResolvedValue([]),
}));

afterEach(() => {
  disposeEditing();
  document.body.innerHTML = "";
});

function type(
  ta: HTMLTextAreaElement,
  data: string,
  init: InputEventInit = {},
): InputEvent {
  const event = new InputEvent("beforeinput", {
    data,
    inputType: "insertText",
    bubbles: true,
    cancelable: true,
    ...init,
  });
  ta.dispatchEvent(event);
  return event;
}

function selected(ta: HTMLTextAreaElement): string {
  return ta.value.slice(ta.selectionStart, ta.selectionEnd);
}

function editing(cb = makeCb()): HTMLTextAreaElement {
  const ta = mountEditing(makeBlock("a", "some text"), cb);
  ta.setSelectionRange(0, ta.value.length);
  return ta;
}

describe("BlockEditor: a delimiter typed over a selection", () => {
  it.each([
    ["*", "**some text**"],
    ["[", "[[some text]]"],
  ])("wraps with %s twice and keeps the text selected", async (key, expected) => {
    const ta = editing();
    expect(type(ta, key).defaultPrevented).toBe(true);
    expect(type(ta, key).defaultPrevented).toBe(true);
    expect(ta.value).toBe(expected);
    expect(selected(ta)).toBe("some text");
    await flush();
    // No ref popup: Enter must not swap the text for a page.
    expect(document.body.textContent).not.toContain("Some page");
  });

  it("commits the wrapped text on Esc", async () => {
    const cb = makeCb();
    const ta = editing(cb);
    type(ta, "~");
    ta.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
    );
    await flush();
    expect(cb.onCommit).toHaveBeenCalledWith("a", "~some text~");
  });

  it("leaves other characters and compositions to the browser", () => {
    const ta = editing();
    expect(type(ta, "x").defaultPrevented).toBe(false);
    expect(type(ta, "*", { isComposing: true }).defaultPrevented).toBe(false);
    expect(ta.value).toBe("some text");
  });

  it("still auto-pairs [ without a selection", () => {
    const ta = editing();
    ta.setSelectionRange(9, 9);
    type(ta, "[");
    expect(ta.value).toBe("some text[]");
    expect(ta.selectionStart).toBe(10);
  });
});
