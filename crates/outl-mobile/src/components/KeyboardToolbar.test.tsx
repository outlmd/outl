import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  recordToStore,
  TOOLBAR_META,
  type ToolbarContext,
} from "@outl/shared/toolbar";

import { KeyboardToolbar } from "./KeyboardToolbar";

let dispose: (() => void) | undefined;
beforeEach(() => {
  const store = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
    removeItem: (k: string) => void store.delete(k),
  });
});
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

function mount() {
  const [context, setContext] = createSignal<ToolbarContext>("text");
  const onAction = vi.fn();
  const host = document.body.appendChild(document.createElement("div"));
  dispose = render(
    () => <KeyboardToolbar context={context()} commands={null} onAction={onAction} />,
    host,
  );
  const labels = () =>
    [...host.querySelectorAll("button")].map((b) => b.getAttribute("aria-label"));
  return { host, labels, setContext, onAction };
}

describe("<KeyboardToolbar />", () => {
  it("follows the context with the pinned slots fixed", () => {
    const { labels, setContext } = mount();
    for (const context of ["code", "table", "text"] as const) {
      setContext(context);
      expect(labels()[0]).toBe(TOOLBAR_META.newLine.label);
      expect(labels().at(-1)).toBe(TOOLBAR_META.done.label);
    }
    setContext("code");
    expect(labels()[1]).toBe(TOOLBAR_META.codeIndent.label);
  });

  it("does not re-read usage counts when the context changes", () => {
    const { labels, setContext } = mount();
    const before = labels();
    for (let i = 0; i < 5; i += 1) recordToStore("redo");
    setContext("code");
    setContext("text");
    expect(labels()).toEqual(before);
  });

  it("fires the item id and keeps focus on pointer down", () => {
    const { host, onAction } = mount();
    const button = host.querySelector("button")!;
    const down = new Event("pointerdown", { bubbles: true, cancelable: true });
    button.dispatchEvent(down);
    button.click();
    expect(down.defaultPrevented).toBe(true);
    expect(onAction).toHaveBeenCalledWith("newLine");
  });
});
