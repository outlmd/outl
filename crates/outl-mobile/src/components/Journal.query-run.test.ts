/**
 * Running a page's `query` blocks when it opens (issue #783).
 *
 * The command was registered on this client and nothing called it, so a
 * query showed whatever another device last synced. The last block here
 * reads `Journal.tsx` as source for the same reason
 * `Journal.load-gate.test.ts` does: a correct runner nobody wires is the
 * bug all over again, and mounting `Journal` would only pin mocks.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageView } from "@outl/shared/api/types";

const commands = vi.hoisted(() => ({ runAutoRunBlocks: vi.fn() }));
vi.mock("@outl/shared/api/commands", () => commands);

import { createQueryRun } from "./Journal.query-run";

function view(id = "pg-1"): PageView {
  return { page: { id, slug: id, title: id, kind: "page" }, outline: [] } as unknown as PageView;
}

function harness(over: { open?: () => string | null; painted?: () => Promise<void> } = {}) {
  const land = vi.fn();
  const run = createQueryRun({
    openPageId: over.open ?? (() => "pg-1"),
    land,
    painted: over.painted ?? (async () => {}),
  });
  return { run, land };
}

beforeEach(() => {
  commands.runAutoRunBlocks.mockReset();
});

describe("createQueryRun", () => {
  it("runs the opened page's queries and lands the refreshed view", async () => {
    const fresh = view();
    commands.runAutoRunBlocks.mockResolvedValue({ ran: 1, view: fresh });
    const { run, land } = harness();

    await run(view());

    expect(commands.runAutoRunBlocks).toHaveBeenCalledWith("pg-1");
    expect(land).toHaveBeenCalledWith(fresh);
  });

  it("asks the backend nothing until the page is painted", async () => {
    commands.runAutoRunBlocks.mockResolvedValue({ ran: 0, view: view() });
    let paint = () => {};
    const { run } = harness({ painted: () => new Promise((r) => (paint = r)) });

    const running = run(view());
    await Promise.resolve();
    expect(commands.runAutoRunBlocks).not.toHaveBeenCalled();

    paint();
    await running;
    expect(commands.runAutoRunBlocks).toHaveBeenCalledOnce();
  });

  it("skips a page the user already left", async () => {
    const { run } = harness({ open: () => "pg-2" });
    await run(view("pg-1"));
    expect(commands.runAutoRunBlocks).not.toHaveBeenCalled();
  });

  it("runs once for a page opened twice before the paint", async () => {
    commands.runAutoRunBlocks.mockResolvedValue({ ran: 0, view: view() });
    const { run } = harness();
    await Promise.all([run(view()), run(view())]);
    expect(commands.runAutoRunBlocks).toHaveBeenCalledOnce();
  });

  it("leaves the screen alone when the page has no query", async () => {
    commands.runAutoRunBlocks.mockResolvedValue({ ran: 0, view: view() });
    const { run, land } = harness();
    await run(view());
    expect(land).not.toHaveBeenCalled();
  });

  it("keeps the page when the run fails", async () => {
    commands.runAutoRunBlocks.mockRejectedValue(new Error("workspace_loading"));
    const { run, land } = harness();
    await expect(run(view())).resolves.toBeUndefined();
    expect(land).not.toHaveBeenCalled();
  });
});

describe("Journal wires the run", () => {
  const JOURNAL = readFileSync(join(import.meta.dirname, "Journal.tsx"), "utf8");

  it("on every navigation and on the boot load", () => {
    expect(JOURNAL).toMatch(/createNavigation\(\{[^}]*onOpened/);
    expect(JOURNAL).toMatch(/createJournalBoot\(\{[^}]*onOpened/);
  });

  it("through the guard that spares a page left and an open editor", () => {
    expect(JOURNAL).toMatch(/createQueryRun\(\{[^}]*pluginSink\.view/);
  });

  it("never by focusing a day in the journal scroll", () => {
    expect(JOURNAL).toMatch(/focus=\{\{ editingId, openView: showView,/);
  });
});
