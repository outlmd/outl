import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ConfirmDialog } from "./ConfirmDialog";
import { DeepLinkAppendDialog } from "./DeepLinkAppendDialog";
import { answerLinkAppend, createLinkAppendDeps } from "./Journal.link-append";

let dispose: (() => void) | undefined;
afterEach(() => {
  answerLinkAppend(false);
  dispose?.();
  document.body.innerHTML = "";
});

const QUESTION = {
  label: "Add to Thursday, 10 December 2026?",
  message: "Shortcuts wants to add this to your journal:",
  detail: "- <b>x</b>\n  - child",
  confirmLabel: "Add",
};

function open() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <DeepLinkAppendDialog />, host);
  const deps = createLinkAppendDeps({ openView: vi.fn(), notify: vi.fn(), setError: vi.fn() });
  const answer = vi.fn();
  void deps.ask(QUESTION).then(answer);
  return answer;
}

const button = (label: string) =>
  [...document.querySelectorAll("button")].find((b) => b.textContent === label)!;

describe("DeepLinkAppendDialog", () => {
  it("renders nothing until a link asks", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(() => <DeepLinkAppendDialog />, host);
    expect(document.querySelector('[role="alertdialog"]')).toBeNull();
  });

  it("shows who asks and the markdown as literal text", () => {
    open();

    const dialog = document.querySelector('[role="alertdialog"]')!;
    expect(dialog.textContent).toContain(QUESTION.label);
    expect(dialog.textContent).toContain(QUESTION.message);
    const pre = dialog.querySelector("pre")!;
    expect(pre.textContent).toBe(QUESTION.detail);
    // Text, never markup: the sender's `<b>` must not become an element.
    expect(pre.querySelector("b")).toBeNull();
    expect(pre.children).toHaveLength(0);
  });

  it("answers yes once on Add", async () => {
    const answer = open();

    button("Add").click();
    button("Add")?.click();

    await vi.waitFor(() => expect(answer).toHaveBeenCalledOnce());
    expect(answer).toHaveBeenCalledWith(true);
    expect(document.querySelector('[role="alertdialog"]')).toBeNull();
  });

  it("never confirms on Cancel", async () => {
    const answer = open();

    button("Cancel").click();

    await vi.waitFor(() => expect(answer).toHaveBeenCalledOnce());
    expect(answer).toHaveBeenCalledWith(false);
  });

  it("never confirms on Escape", async () => {
    const answer = open();

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));

    await vi.waitFor(() => expect(answer).toHaveBeenCalledWith(false));
    expect(answer).not.toHaveBeenCalledWith(true);
  });

  it("draws Add in the accent tone, not the destructive one", () => {
    open();

    expect(button("Add").className).toContain("outl-accent");
    expect(button("Add").className).not.toContain("outl-destructive");
  });
});

describe("ConfirmDialog tone", () => {
  it("keeps the confirm button destructive unless a caller asks otherwise", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(
      () => <ConfirmDialog open title="Delete?" message="m" onCancel={() => {}} onConfirm={() => {}} />,
      host,
    );

    expect(button("Delete").className).toContain("outl-destructive");
    expect(document.querySelector("pre")).toBeNull();
  });
});
