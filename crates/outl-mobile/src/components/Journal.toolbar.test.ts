import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { pluginList, pluginRun } from "@outl/shared/api/commands";

import { createJournalToolbar, type JournalToolbarDeps, type ToolbarState } from "./Journal.toolbar";

vi.mock("@outl/shared/api/commands", () => ({ pluginList: vi.fn(), pluginRun: vi.fn() }));
vi.mock("../lib/haptics", () => ({ haptic: vi.fn() }));

type Bridge = { __outlToolbar?: (a: string) => void; __outlToolbarState?: ToolbarState };
const bridge = window as unknown as Bridge;
const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const handlerNames = ["indent", "outdent", "moveUp", "moveDown", "undo", "redo"] as const;

let dispose: (() => void) | undefined;
beforeEach(() => {
  vi.mocked(pluginList).mockReset().mockResolvedValue([]);
  vi.mocked(pluginRun).mockReset();
});
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
});

function setup(text: string, caret = text.length) {
  const el = document.body.appendChild(document.createElement("textarea"));
  el.value = text;
  el.setSelectionRange(caret, caret);
  return createRoot((d) => {
    dispose = d;
    const [editingId, setEditingId] = createSignal<string | null>("blk");
    const [draft, setDraft] = createSignal(text);
    const [textarea] = createSignal<HTMLTextAreaElement | null>(el);
    const [pluginsOpen, setPluginsOpen] = createSignal(false);
    const trash = vi.fn();
    const deps: JournalToolbarDeps = {
      ...(Object.fromEntries(handlerNames.map((n) => [n, vi.fn()])) as unknown as Pick<
        JournalToolbarDeps,
        (typeof handlerNames)[number]
      >),
      toggleTodo: vi.fn(),
      delete: vi.fn(),
      appendBlock: vi.fn(),
      createAfter: vi.fn(),
      commitEdit: vi.fn(async () => true),
      editingId,
      draft,
      setDraft,
      activeTextarea: textarea,
      paletteHandlers: () => ({ OpenTrash: trash }) as never,
      pageId: () => "page",
      pluginSink: { message: vi.fn(), views: vi.fn(), view: vi.fn() },
      pluginsOpen,
      setError: vi.fn(),
    };
    const toolbar = createJournalToolbar(deps);
    return { el, deps, toolbar, trash, draft, setDraft, setEditingId, setPluginsOpen };
  });
}

describe("journal toolbar — context", () => {
  it("follows the caret and code-driven draft changes", async () => {
    const t = setup("intro\n```js\nx", 0);
    await tick();
    expect(t.toolbar.context()).toBe("text");

    t.el.setSelectionRange(t.el.value.length, t.el.value.length);
    t.el.dispatchEvent(new Event("keyup"));
    expect(t.toolbar.context()).toBe("code");
    expect(bridge.__outlToolbarState).toEqual({ context: "code", commands: null });

    t.el.value = "plain";
    t.setDraft("plain");
    await tick();
    expect(t.toolbar.context()).toBe("text");
  });

  it("removes its listeners with the owner", async () => {
    const t = setup("```js\nx", 0);
    await tick();
    const remove = vi.spyOn(t.el, "removeEventListener");
    dispose?.();
    dispose = undefined;
    expect(remove).toHaveBeenCalledTimes(5);
  });
});

describe("journal toolbar — edits", () => {
  it("applies a code edit through the native bridge", () => {
    const t = setup("```js\nx\n```", 7);
    bridge.__outlToolbar!("codeIndent");
    expect(t.el.value).toBe("```js\n  x\n```");
    expect(t.draft()).toBe(t.el.value);
    expect(t.el.selectionStart).toBe(9);
  });

  it("closes the fence and parks at the end before creating a block", () => {
    const t = setup("```js\nx", 6);
    let seen: [string, number] | undefined;
    t.deps.createAfter = vi.fn(() => {
      seen = [t.el.value, t.el.selectionStart];
    });
    t.toolbar.dispatch("exitFence");
    expect(seen).toEqual(["```js\nx\n```", 11]);
  });

  it("does nothing without an edited, connected textarea", () => {
    const t = setup("```js\nx");
    t.el.remove();
    t.toolbar.dispatch("codeIndent");
    t.toolbar.dispatch("exitFence");
    expect(t.el.value).toBe("```js\nx");
    expect(t.deps.createAfter).not.toHaveBeenCalled();
  });

  it("inserts a pair with the caret inside", () => {
    const t = setup("a ");
    t.toolbar.dispatch("insertRef");
    expect(t.el.value).toBe("a [[]]");
    expect(t.el.selectionStart).toBe(4);
  });
});

describe("journal toolbar — commands", () => {
  it("commits before running, and not at all if the commit fails", async () => {
    const t = setup("a");
    t.toolbar.dispatch("cmd:OpenTrash");
    await tick();
    expect(t.deps.commitEdit).toHaveBeenCalledTimes(1);
    expect(t.trash).toHaveBeenCalledTimes(1);

    t.deps.commitEdit = vi.fn(async () => false);
    t.toolbar.dispatch("cmd:OpenTrash");
    t.toolbar.dispatch("plugin:words:count");
    await tick();
    expect(t.trash).toHaveBeenCalledTimes(1);
    expect(pluginRun).not.toHaveBeenCalled();
  });

  it("refuses typing while the commit is still saving", async () => {
    const t = setup("a");
    let finish!: (saved: boolean) => void;
    t.deps.commitEdit = vi.fn(() => new Promise<boolean>((resolve) => (finish = resolve)));
    t.toolbar.dispatch("cmd:OpenTrash");
    expect(t.el.readOnly).toBe(true);
    finish(false);
    await tick();
    expect(t.el.readOnly).toBe(false);
    expect(t.trash).not.toHaveBeenCalled();
  });

  it("runs a plugin command and applies its reply", async () => {
    vi.mocked(pluginRun).mockResolvedValue({
      notifications: ["3 words"],
      errors: [],
      views: [],
      view: null,
    } as never);
    const t = setup("a");
    t.setEditingId(null);
    t.toolbar.dispatch("plugin:words:count");
    await tick();
    expect(pluginRun).toHaveBeenCalledWith("words", "count", "page");
    expect(t.deps.pluginSink.message).toHaveBeenCalledWith("3 words");
  });

  it("publishes the list once loaded and keeps it when a refresh fails", async () => {
    const t = setup("a");
    await t.toolbar.loadCommands();
    const loaded = bridge.__outlToolbarState!.commands!;
    expect(loaded.length).toBeGreaterThan(0);
    expect(Object.keys(loaded[0])).toEqual(["id", "label"]);

    vi.mocked(pluginList).mockRejectedValue(new Error("down"));
    t.setPluginsOpen(true);
    t.setPluginsOpen(false);
    await tick();
    expect(pluginList).toHaveBeenCalledTimes(2);
    expect(bridge.__outlToolbarState!.commands).toEqual(loaded);
  });
});
