/**
 * A stream preview row is a read-only drawing of another day's block.
 * It must not look like, or behave as, an outline row of the page on
 * screen: no `data-block-id` (cursor and find query that), no context
 * menu, no selection write, no Run, no property editor. Every gesture
 * funnels into `onActivate`, which moves focus to that day first.
 * Following a link is the exception: it navigates without activating.
 */
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BlockNode } from "@outl/shared/api/types";

vi.mock("@outl/shared/api/commands", () => ({
  listTemplates: vi.fn(() => Promise.resolve([])),
  runCodeBlock: vi.fn(),
  setBlockProperty: vi.fn(),
}));
vi.mock("@outl/shared/plugins/transformer-registry", () => ({
  runTransform: vi.fn(),
  transformerFor: vi.fn(() => null),
}));

vi.mock("../lib/outline-navigation", () => ({
  handleRefClick: vi.fn(() => Promise.resolve()),
  handleTagClick: vi.fn(),
  handleLinkClick: vi.fn(),
  handleOpenPage: vi.fn(() => Promise.resolve()),
}));

import { runCodeBlock } from "@outl/shared/api/commands";

import {
  handleLinkClick,
  handleRefClick,
  handleTagClick,
} from "../lib/outline-navigation";
import { appState, setAppState } from "../lib/store";
import { StreamPreviewRow } from "./StreamPreviewRow";

function node(id: string, text: string, over: Partial<BlockNode> = {}): BlockNode {
  return {
    id,
    text,
    todo: null,
    tokens: [{ kind: "plain", value: text }],
    properties: [],
    collapsed: false,
    children: [],
    ...over,
  } as BlockNode;
}

let dispose: (() => void) | undefined;

function mount(block: BlockNode, onActivate = vi.fn()) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <StreamPreviewRow node={block} onActivate={onActivate} />, host);
  return { host, onActivate };
}

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setAppState("selectedBlockId", null);
  vi.clearAllMocks();
});

describe("StreamPreviewRow", () => {
  it("preview_rows_never_carry_data_block_id", () => {
    const child = node("c1", "child");
    const { host } = mount(node("b1", "parent", { children: [child] }));
    expect(host.querySelector("[data-block-id]")).toBeNull();
    expect(host.querySelector('[data-stream-block-id="b1"]')).not.toBeNull();
    expect(host.querySelector('[data-stream-block-id="c1"]')).not.toBeNull();
  });

  it("preview_click_never_writes_selected_block_id_before_activate", () => {
    setAppState("selectedBlockId", "keep-me");
    let seenAtActivate: string | null | undefined;
    const onActivate = vi.fn(() => {
      seenAtActivate = appState.selectedBlockId;
    });
    const { host } = mount(node("b1", "hello"), onActivate);
    host.querySelector<HTMLElement>("[data-find-body]")!.click();
    expect(onActivate).toHaveBeenCalledWith("b1", "edit");
    expect(seenAtActivate).toBe("keep-me");
    expect(appState.selectedBlockId).toBe("keep-me");
  });

  it("preview_has_no_context_menu", () => {
    const { host } = mount(node("b1", "hello"));
    const ev = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    host.querySelector('[data-stream-block-id="b1"]')!.dispatchEvent(ev);
    // The native menu is left alone: nothing in the row claims the event.
    expect(ev.defaultPrevented).toBe(false);
  });

  it("preview_code_fence_run_requires_focus", () => {
    const { host, onActivate } = mount(node("b1", "```js\n1+1\n```"));
    const run = [...host.querySelectorAll("button")].find((b) =>
      (b.textContent ?? "").includes("Run"),
    );
    // Either no Run button, or it only moves focus: never executes.
    run?.click();
    expect(runCodeBlock).not.toHaveBeenCalled();
    if (run) expect(onActivate).toHaveBeenCalledWith("b1", "focus");
  });

  it("preview_has_no_property_editor", () => {
    const { host } = mount(
      node("b1", "hello", { properties: [["remind", "tomorrow"]] }),
    );
    expect(host.querySelector("input")).toBeNull();
    expect(host.textContent).toContain("tomorrow");
  });

  it("todo_bullet_toggles_through_activate", () => {
    const { host, onActivate } = mount(node("b1", "task", { todo: "TODO" }));
    host.querySelector<HTMLButtonElement>("button[data-todo]")!.click();
    expect(onActivate).toHaveBeenCalledWith("b1", "toggle-todo");
  });

  it("ref_click_in_preview_navigates_without_activating", () => {
    setAppState("selectedBlockId", "keep-me");
    const { host, onActivate } = mount(
      node("b1", "see [[Project]]", {
        tokens: [
          { kind: "plain", value: "see " },
          { kind: "ref", value: "Project" },
        ],
      }),
    );
    host.querySelector<HTMLElement>('[data-outl-ref="Project"]')!.click();
    expect(handleRefClick).toHaveBeenCalledWith("Project");
    expect(onActivate).not.toHaveBeenCalled();
    expect(appState.selectedBlockId).toBe("keep-me");
  });

  it("click_outside_a_link_in_preview_still_activates", () => {
    const { host, onActivate } = mount(
      node("b1", "see [[Project]]", {
        tokens: [
          { kind: "plain", value: "see " },
          { kind: "ref", value: "Project" },
        ],
      }),
    );
    host.querySelector<HTMLElement>("[data-find-body]")!.click();
    expect(onActivate).toHaveBeenCalledWith("b1", "edit");
    expect(handleRefClick).not.toHaveBeenCalled();
  });

  it("tag_click_in_preview_navigates_without_activating", () => {
    const { host, onActivate } = mount(
      node("b1", "#idea", { tokens: [{ kind: "tag", value: "#idea" }] }),
    );
    host.querySelector<HTMLElement>("[data-outl-tag]")!.click();
    expect(handleTagClick).toHaveBeenCalledWith("#idea");
    expect(onActivate).not.toHaveBeenCalled();
  });

  it("url_click_in_preview_opens_without_activating", () => {
    const { host, onActivate } = mount(
      node("b1", "docs", {
        tokens: [{ kind: "link", value: "docs", href: "https://outl.app" }],
      }),
    );
    host.querySelector<HTMLElement>("[data-outl-link]")!.click();
    expect(handleLinkClick).toHaveBeenCalledWith("https://outl.app");
    expect(onActivate).not.toHaveBeenCalled();
  });
});
