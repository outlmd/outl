import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  addCommandInStore,
  recordToStore,
  TOOLBAR_META,
  type ToolbarCommandDescriptor,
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

function mount(commands: readonly ToolbarCommandDescriptor[] | null = null) {
  const [context, setContext] = createSignal<ToolbarContext>("text");
  const onAction = vi.fn();
  const host = document.body.appendChild(document.createElement("div"));
  dispose = render(
    () => <KeyboardToolbar context={context()} commands={commands} onAction={onAction} />,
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

  it("names every button, commands included, in every context", () => {
    const commands = [
      { id: "cmd:openToday", label: "Open today" },
      { id: "plugin:words:count", label: " " },
    ];
    for (const context of ["text", "code", "table"] as const) {
      for (const { id } of commands) addCommandInStore(context, id);
    }
    const { host, setContext } = mount(commands);
    for (const context of ["text", "code", "table"] as const) {
      setContext(context);
      const buttons = [...host.querySelectorAll("button")];
      for (const button of buttons) {
        expect(button.getAttribute("aria-label")?.trim()).toBeTruthy();
        expect(button.title).toBe(button.getAttribute("aria-label"));
      }
      const names = buttons.map((b) => b.title);
      expect(names).toContain("Open today");
      expect(names).toContain("count");
    }
  });

  it("keeps the pinned buttons outside the fading strip", () => {
    const { host } = mount();
    const buttons = [...host.querySelectorAll("button")];
    expect(buttons[0]!.closest("[data-fade]")).toBeNull();
    expect(buttons.at(-1)!.closest("[data-fade]")).toBeNull();
    expect(buttons[1]!.closest("[data-fade]")).not.toBeNull();
  });

  it("paints Delete with the destructive colour alone", () => {
    const { host } = mount();
    const button = host.querySelector(`[aria-label="${TOOLBAR_META.delete.label}"]`)!;
    expect(button.classList).toContain("text-(--color-outl-destructive)");
    expect(button.classList).not.toContain("text-(--color-outl-fg)");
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

  it("keeps focus on pointer down between buttons", () => {
    const { host } = mount();
    const down = new Event("pointerdown", { bubbles: true, cancelable: true });
    host.querySelector("[data-fade]")!.firstElementChild!.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(true);
  });
});
