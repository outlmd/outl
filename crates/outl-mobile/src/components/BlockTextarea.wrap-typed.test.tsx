/**
 * Typing a Markdown delimiter over a selection. The draft is a signal,
 * so the `value=` re-binding runs as it does in the app.
 */
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";

import { EditableTextarea } from "./BlockTextarea";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
});

function mount(initial: string) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const [value, setValue] = createSignal(initial);
  dispose = render(
    () => (
      <EditableTextarea value={value()} onInput={setValue} onBlur={() => {}} />
    ),
    host,
  );
  const ta = host.querySelector("textarea")!;
  ta.setSelectionRange(0, initial.length);
  return { ta, value };
}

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

describe("EditableTextarea: a delimiter typed over a selection", () => {
  it.each([
    ["*", "**some text**"],
    ["[", "[[some text]]"],
  ])("wraps with %s twice and keeps the text selected", async (key, expected) => {
    const { ta, value } = mount("some text");
    expect(type(ta, key).defaultPrevented).toBe(true);
    await Promise.resolve();
    expect(type(ta, key).defaultPrevented).toBe(true);
    await Promise.resolve();
    expect(value()).toBe(expected);
    expect(ta.value).toBe(expected);
    expect(selected(ta)).toBe("some text");
  });

  it("leaves other characters and compositions to the webview", () => {
    const { ta } = mount("some text");
    expect(type(ta, "x").defaultPrevented).toBe(false);
    expect(type(ta, "*", { isComposing: true }).defaultPrevented).toBe(false);
    expect(ta.value).toBe("some text");
  });

  it("still auto-pairs [ without a selection", () => {
    const { ta } = mount("some text");
    ta.setSelectionRange(9, 9);
    type(ta, "[");
    expect(ta.value).toBe("some text[]");
    expect(ta.selectionStart).toBe(10);
  });
});
