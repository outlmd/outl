import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageView } from "@outl/shared/api/types";

import {
  answerLinkAppend,
  createLinkAppendDeps,
  linkAppendQuestion,
  startLinkAppend,
} from "./Journal.link-append";

const core = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => core);

const commands = vi.hoisted(() => ({
  openJournalFor: vi.fn(),
  openPageBySlug: vi.fn(),
}));
vi.mock("@outl/shared/api/commands", () => commands);

const landing = vi.hoisted(() => ({ revealCentred: vi.fn() }));
vi.mock("./Journal.landing", () => landing);

function view(slug: string): PageView {
  return { page: { id: `id-${slug}`, slug, title: slug, kind: "journal" }, outline: [] } as unknown as PageView;
}

function nav() {
  return { openView: vi.fn(), notify: vi.fn(), setError: vi.fn() };
}

/** What the backend would answer, by command name. */
function backend(replies: Record<string, unknown>) {
  core.invoke.mockImplementation(async (cmd: string) => {
    if (cmd in replies) return replies[cmd];
    throw new Error(`unexpected command ${cmd}`);
  });
}

const called = (cmd: string) => core.invoke.mock.calls.filter(([c]) => c === cmd).length;

const PENDING = {
  state: "pending",
  nonce: "n1",
  date: "2026-12-10",
  source: "Shortcuts",
  markdown: "- <b>x</b>",
};

beforeEach(() => {
  core.invoke.mockReset();
  for (const fn of Object.values(commands)) fn.mockReset();
  landing.revealCentred.mockReset();
  // The reveal runs on the next frame in the app; run it inline here.
  vi.stubGlobal("requestAnimationFrame", (cb: () => void) => {
    cb();
    return 0;
  });
  answerLinkAppend(false);
});

describe("startLinkAppend", () => {
  it("opens a block that already exists without asking or writing", async () => {
    const n = nav();
    backend({ deep_link_append_status: { state: "existing", slug: "2026-12-10", block_id: "b1" } });
    commands.openJournalFor.mockResolvedValue(view("2026-12-10"));

    await startLinkAppend(n, "n1");

    expect(linkAppendQuestion()).toBeNull();
    expect(commands.openJournalFor).toHaveBeenCalledWith("2026-12-10");
    expect(n.openView).toHaveBeenCalledOnce();
    expect(landing.revealCentred).toHaveBeenCalledWith("b1");
    expect(called("deep_link_append_confirm")).toBe(0);
    expect(called("deep_link_append_cancel")).toBe(0);
  });

  it("opens an existing block on a plain page by slug, not as a journal", async () => {
    const n = nav();
    backend({ deep_link_append_status: { state: "existing", slug: "inbox", block_id: "b2" } });
    commands.openPageBySlug.mockResolvedValue(view("inbox"));

    await startLinkAppend(n, "n1");

    expect(commands.openPageBySlug).toHaveBeenCalledWith("inbox");
    expect(commands.openJournalFor).not.toHaveBeenCalled();
  });

  it("opens the day and says so for a block that was deleted, without asking", async () => {
    const n = nav();
    backend({ deep_link_append_status: { state: "trashed", date: "2026-12-10" } });
    commands.openJournalFor.mockResolvedValue(view("2026-12-10"));

    await startLinkAppend(n, "n1");

    expect(linkAppendQuestion()).toBeNull();
    expect(n.openView).toHaveBeenCalledOnce();
    expect(n.notify).toHaveBeenCalledWith(expect.stringContaining("Restore it from Trash"));
    expect(called("deep_link_append_confirm")).toBe(0);
  });

  it("asks, and writes once only after Add, then lands on the block", async () => {
    const n = nav();
    const landed = view("2026-12-10");
    backend({
      deep_link_append_status: PENDING,
      deep_link_append_confirm: { view: landed, block_id: "new-1" },
    });

    const done = startLinkAppend(n, "n1");
    await vi.waitFor(() => expect(linkAppendQuestion()).not.toBeNull());
    expect(linkAppendQuestion()?.detail).toBe("- <b>x</b>");
    expect(called("deep_link_append_confirm")).toBe(0);

    answerLinkAppend(true);
    await done;

    expect(called("deep_link_append_confirm")).toBe(1);
    expect(called("deep_link_append_cancel")).toBe(0);
    expect(n.openView).toHaveBeenCalledWith(landed);
    expect(landing.revealCentred).toHaveBeenCalledWith("new-1");
  });

  it("cancels on No and leaves the user where they were", async () => {
    const n = nav();
    backend({ deep_link_append_status: PENDING, deep_link_append_cancel: null });

    const done = startLinkAppend(n, "n1");
    await vi.waitFor(() => expect(linkAppendQuestion()).not.toBeNull());
    answerLinkAppend(false);
    await done;

    expect(called("deep_link_append_cancel")).toBe(1);
    expect(called("deep_link_append_confirm")).toBe(0);
    expect(n.openView).not.toHaveBeenCalled();
  });

  it("reports a failure in the backend's words", async () => {
    const n = nav();
    core.invoke.mockRejectedValue("link expired");

    await startLinkAppend(n, "n1");

    expect(n.setError).toHaveBeenCalledWith("link expired");
    expect(n.openView).not.toHaveBeenCalled();
  });
});

describe("createLinkAppendDeps", () => {
  it("takes the question through the injected ask", async () => {
    const ask = vi.fn().mockResolvedValue(true);
    const deps = createLinkAppendDeps(nav(), ask);
    const q = { label: "l", message: "m", detail: "d", confirmLabel: "Add" };

    await expect(deps.ask(q)).resolves.toBe(true);
    expect(ask).toHaveBeenCalledWith(q);
  });
});
