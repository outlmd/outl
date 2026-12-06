/**
 * In the journal stream the open page can change while a block op is in
 * flight: a tap on another day's preview makes that day the page on screen.
 * The reply is then about the day the user just left, and folding it in with
 * `applyView` would put that day back on screen, under a caret that has
 * already moved. Every reply is dropped unless its page is still the open one.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, PageView } from "@outl/shared/api/types";
import { createBlockOps, type JournalBlockDeps } from "./Journal.block-ops";

vi.mock("../lib/haptics", () => ({ haptic: vi.fn() }));

const commands = vi.hoisted(() => ({
  copyBlockEmbed: vi.fn(),
  copyBlockMarkdown: vi.fn(),
  copyBlockRef: vi.fn(),
  cutBlock: vi.fn(),
  deleteBlock: vi.fn(),
  editBlock: vi.fn(),
  indentBlock: vi.fn(),
  moveBlockDown: vi.fn(),
  moveBlockUp: vi.fn(),
  outdentBlock: vi.fn(),
  pasteBlockAfter: vi.fn(),
  pasteMarkdown: vi.fn(),
  toggleTodo: vi.fn(),
}));
vi.mock("@outl/shared/api/commands", () => commands);

const block = (id: string): BlockNode =>
  ({ id, text: id, tokens: [], children: [], collapsed: false, todo: null, properties: [] }) as unknown as BlockNode;

const pageView = (id: string): PageView =>
  ({ page: { id, slug: id, title: "", kind: "journal" }, outline: [block("b1")] }) as unknown as PageView;

function harness() {
  const state = {
    open: "page-today",
    applied: [] as PageView[],
    setViews: [] as PageView[],
    editing: null as string | null,
  };
  const deps: JournalBlockDeps = {
    pageId: () => state.open,
    view: () => pageView(state.open),
    withError: async (fn) => fn(),
    applyView: (v) => state.applied.push(v),
    setView: (v) => state.setViews.push(v),
    editingId: () => state.editing,
    setEditingId: (id) => {
      state.editing = id;
    },
    draft: () => "draft",
    setDraft: () => {},
    blockClipboard: () => "md",
    setBlockClipboard: () => {},
    setPendingDelete: () => {},
    activeTextarea: () => null,
  };
  return { state, ops: createBlockOps(deps) };
}

/** A promise the test settles by hand, after the open page has moved. */
function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

beforeEach(() => {
  for (const fn of Object.values(commands)) fn.mockReset();
});

describe("a reply about a day that is no longer open", () => {
  it("stale_block_op_reply_is_dropped", async () => {
    const { state, ops } = harness();
    const reply = deferred<PageView>();
    commands.indentBlock.mockReturnValue(reply.promise);

    const pending = ops.indent("b1");
    state.open = "page-yesterday";
    reply.resolve(pageView("page-today"));
    await pending;

    expect(state.applied).toEqual([]);
  });

  it("a_reply_for_the_open_page_still_lands", async () => {
    const { state, ops } = harness();
    commands.indentBlock.mockResolvedValue(pageView("page-today"));

    await ops.indent("b1");

    expect(state.applied).toHaveLength(1);
  });

  it("delete_toggle_paste_and_cut_drop_it_too", async () => {
    const { state, ops } = harness();
    const first = deferred<PageView>();
    commands.deleteBlock.mockReturnValue(first.promise);
    const del = ops.performDelete("b1");
    state.open = "page-yesterday";
    first.resolve(pageView("page-today"));
    await del;

    state.open = "page-today";
    const second = deferred<PageView>();
    commands.toggleTodo.mockReturnValue(second.promise);
    const toggle = ops.toggleTodo("b1");
    state.open = "page-yesterday";
    second.resolve(pageView("page-today"));
    await toggle;

    state.open = "page-today";
    const third = deferred<{ view: PageView }>();
    commands.pasteBlockAfter.mockReturnValue(third.promise);
    const paste = ops.pasteBlock("b1");
    state.open = "page-yesterday";
    third.resolve({ view: pageView("page-today") });
    await paste;

    state.open = "page-today";
    const fourth = deferred<{ view: PageView; markdown: string }>();
    commands.cutBlock.mockReturnValue(fourth.promise);
    const cut = ops.cutBlock("b1");
    state.open = "page-yesterday";
    fourth.resolve({ view: pageView("page-today"), markdown: "x" });
    await cut;

    expect(state.applied).toEqual([]);
  });

  it("the_pre_commit_of_an_edited_block_is_dropped_as_well", async () => {
    const { state, ops } = harness();
    state.editing = "b1";
    const commit = deferred<PageView>();
    commands.editBlock.mockReturnValue(commit.promise);
    commands.toggleTodo.mockResolvedValue(pageView("page-yesterday"));

    const pending = ops.toggleTodo("b1");
    state.open = "page-yesterday";
    commit.resolve(pageView("page-today"));
    await pending;

    expect(state.setViews).toEqual([]);
  });
});
