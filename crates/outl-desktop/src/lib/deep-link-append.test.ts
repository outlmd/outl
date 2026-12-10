/**
 * `linkAppendDeps`: how the shared deep-link flow lands on this client.
 *
 * The flow (ask, then confirm once, then navigate) is
 * `@outl/shared/api/link-append-flow`'s and is pinned there; what is under test
 * here is the mapping: the question reaches the dialog with the sender and
 * the exact text, a no cancels and never confirms, a yes confirms once and
 * selects the block, and a link whose block already exists navigates
 * without asking.
 */

import { invoke } from "@tauri-apps/api/core";
import { afterAll, afterEach, describe, expect, it, vi } from "vitest";

import { runLinkAppend } from "@outl/shared/api/link-append-flow";
import type { BlockNode, PageMeta, PageView } from "@outl/shared/api/types";

import {
  answerConfirm,
  askConfirm,
  pendingConfirm,
  registerConfirmSurface,
} from "./confirm";
import { linkAppendDeps, type LinkAppendEnv } from "./deep-link-append";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

// `<ConfirmDialog />` answers in the app; the tests answer in its place.
const unregister = registerConfirmSurface();
afterAll(unregister);

const PAGE: PageMeta = {
  id: "p1",
  slug: "2026-12-10",
  title: "2026-12-10",
  kind: "journal",
};

function block(id: string): BlockNode {
  return {
    id,
    text: id,
    todo: null,
    tokens: [],
    collapsed: false,
    properties: [],
    children: [],
  };
}

function view(blocks: string[], page: PageMeta = PAGE): PageView {
  return {
    page,
    outline: blocks.map(block),
    backlinks: [],
    backlinks_order: "newest",
  } as PageView;
}

const pending = {
  state: "pending",
  nonce: "n1",
  date: "2026-12-10",
  source: "Shortcuts",
  markdown: "- call <b>mum</b>",
};

/** Route the three deep-link commands to canned replies. */
function backend(
  status: unknown,
  landed: unknown = { view: view(["a", "new"]), block_id: "new" },
) {
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd === "deep_link_append_status") return status;
    if (cmd === "deep_link_append_confirm") return landed;
    if (cmd === "deep_link_append_cancel") return undefined;
    throw new Error(`unexpected command ${cmd}`);
  });
}

const calls = (name: string) =>
  vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === name);

function fakeEnv(over: Partial<LinkAppendEnv> = {}): LinkAppendEnv {
  return {
    ask: vi.fn(async () => true),
    show: vi.fn(),
    openPage: vi.fn(async () => view(["a", "b"])),
    openDay: vi.fn(async () => view(["a"])),
    focusBlock: vi.fn(),
    notify: vi.fn(),
    setError: vi.fn(),
    ...over,
  };
}

const run = (env: LinkAppendEnv) => runLinkAppend("n1", linkAppendDeps(env));

afterEach(() => {
  vi.mocked(invoke).mockReset();
});

describe("linkAppendDeps", () => {
  it("asks with the sender, the exact text and an Add button", async () => {
    backend(pending);
    const env = fakeEnv();
    await run(env);

    const [request] = vi.mocked(env.ask).mock.calls[0];
    expect(request.message).toContain("Shortcuts");
    expect(request.detail).toBe("- call <b>mum</b>");
    expect(request.confirmLabel).toBe("Add");
    expect(request.title).toBe("Add to Thursday, 10 December 2026?");
    // Adding a line is not the destructive role.
    expect(request.destructive).toBeUndefined();
  });

  it("puts the question in the app's confirm dialog with the text intact", async () => {
    backend(pending);
    const done = runLinkAppend(
      "n1",
      linkAppendDeps(fakeEnv({ ask: askConfirm })),
    );
    await vi.waitFor(() => expect(pendingConfirm()).not.toBeNull());
    expect(pendingConfirm()?.detail).toBe("- call <b>mum</b>");
    expect(pendingConfirm()?.title).toBe("Add to Thursday, 10 December 2026?");
    expect(pendingConfirm()?.destructive).toBeUndefined();
    answerConfirm(false);
    await done;
  });

  it("Cancel drops the proposal and never confirms", async () => {
    backend(pending);
    const env = fakeEnv({ ask: vi.fn(async () => false) });
    await run(env);

    expect(calls("deep_link_append_cancel")).toHaveLength(1);
    expect(calls("deep_link_append_cancel")[0][1]).toEqual({ nonce: "n1" });
    expect(calls("deep_link_append_confirm")).toHaveLength(0);
    expect(env.show).not.toHaveBeenCalled();
  });

  it("Add confirms exactly once, paints the page and selects the new block", async () => {
    backend(pending);
    const env = fakeEnv();
    await run(env);

    expect(calls("deep_link_append_confirm")).toHaveLength(1);
    expect(calls("deep_link_append_cancel")).toHaveLength(0);
    expect(env.show).toHaveBeenCalledTimes(1);
    expect(
      vi.mocked(env.show).mock.calls[0][0].outline.map((b) => b.id),
    ).toEqual(["a", "new"]);
    expect(env.focusBlock).toHaveBeenCalledWith("new");
    expect(env.setError).not.toHaveBeenCalled();
  });

  it("selects nothing when the landed block is not on the painted page", async () => {
    backend(pending, { view: view(["a"]), block_id: "gone" });
    const env = fakeEnv();
    await run(env);
    expect(env.show).toHaveBeenCalledTimes(1);
    expect(env.focusBlock).not.toHaveBeenCalled();
  });

  it("an existing block opens its page and selects it, with no dialog and no write", async () => {
    backend({ state: "existing", slug: "2026-12-10", block_id: "b" });
    const env = fakeEnv();
    await run(env);

    expect(env.ask).not.toHaveBeenCalled();
    expect(env.openPage).toHaveBeenCalledWith("2026-12-10");
    expect(env.show).toHaveBeenCalledTimes(1);
    expect(env.focusBlock).toHaveBeenCalledWith("b");
    expect(calls("deep_link_append_confirm")).toHaveLength(0);
  });

  it("a deleted block opens the day and says so", async () => {
    backend({ state: "trashed", date: "2026-12-10" });
    const env = fakeEnv();
    await run(env);

    expect(env.ask).not.toHaveBeenCalled();
    expect(env.openDay).toHaveBeenCalledWith("2026-12-10");
    expect(env.show).toHaveBeenCalledTimes(1);
    expect(env.notify).toHaveBeenCalledTimes(1);
    expect(calls("deep_link_append_confirm")).toHaveLength(0);
  });

  it("a failure lands on the status line and writes nothing", async () => {
    backend(pending);
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "deep_link_append_status") return pending;
      throw "That link expired.";
    });
    const env = fakeEnv();
    await run(env);
    expect(env.setError).toHaveBeenCalledWith("That link expired.");
    expect(env.show).not.toHaveBeenCalled();
  });
});
