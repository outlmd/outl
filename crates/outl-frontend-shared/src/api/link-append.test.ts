import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...a: unknown[]) => invoke(...a),
}));

import {
  linkAppendCopy,
  longDay,
  runLinkAppend,
  type LinkAppendDeps,
} from "./link-append-flow";
import type { LinkAppendStatus } from "./link-append";

const pending: Extract<LinkAppendStatus, { state: "pending" }> = {
  state: "pending",
  nonce: "n1",
  date: "2026-12-10",
  source: "calblend",
  markdown: "- Weekly sync\n  - [[@Ana]]\n  - [[@Bruno]]",
};

function deps(answer: boolean): LinkAppendDeps {
  return {
    ask: vi.fn(async () => answer),
    land: vi.fn(),
    openExisting: vi.fn(),
    openDay: vi.fn(),
    notify: vi.fn(),
    setError: vi.fn(),
  };
}

/** Route `invoke` by command name. */
function backend(status: LinkAppendStatus) {
  invoke.mockImplementation(async (cmd: string) => {
    if (cmd === "deep_link_append_status") return status;
    if (cmd === "deep_link_append_confirm")
      return { view: { page: { slug: "2026-12-10" } }, block_id: "B1" };
    return undefined;
  });
}

const calls = (cmd: string) => invoke.mock.calls.filter(([c]) => c === cmd);

beforeEach(() => {
  invoke.mockReset();
});

describe("linkAppendCopy", () => {
  it("names the sender, the day and shows the markdown verbatim", () => {
    const q = linkAppendCopy(pending);
    expect(q.label).toBe("Add to Thursday, 10 December 2026?");
    expect(q.message).toBe("calblend wants to add this to your journal:");
    expect(q.detail).toBe(pending.markdown);
    expect(q.confirmLabel).toBe("Add");
  });

  it("calls a sender that did not name itself 'unknown app'", () => {
    expect(linkAppendCopy({ ...pending, source: null }).message).toBe(
      "unknown app wants to add this to your journal:",
    );
  });

  it("does not move the weekday with the viewer's timezone", () => {
    expect(longDay("2026-01-01")).toBe("Thursday, 1 January 2026");
    expect(longDay("nonsense")).toBe("nonsense");
  });
});

describe("runLinkAppend", () => {
  it("asks with the source and text, and Add confirms exactly once", async () => {
    backend(pending);
    const d = deps(true);
    await runLinkAppend("n1", d);
    expect(d.ask).toHaveBeenCalledTimes(1);
    expect(vi.mocked(d.ask).mock.calls[0][0]).toMatchObject({
      message: expect.stringContaining("calblend"),
      detail: pending.markdown,
      confirmLabel: "Add",
    });
    expect(calls("deep_link_append_confirm")).toEqual([
      ["deep_link_append_confirm", { nonce: "n1" }],
    ]);
    expect(calls("deep_link_append_cancel")).toHaveLength(0);
    expect(d.land).toHaveBeenCalledWith({ page: { slug: "2026-12-10" } }, "B1");
  });

  it("Cancel writes nothing: cancel is called, confirm never is", async () => {
    backend(pending);
    const d = deps(false);
    await runLinkAppend("n1", d);
    expect(calls("deep_link_append_confirm")).toHaveLength(0);
    expect(calls("deep_link_append_cancel")).toEqual([
      ["deep_link_append_cancel", { nonce: "n1" }],
    ]);
    expect(d.land).not.toHaveBeenCalled();
    expect(d.openDay).not.toHaveBeenCalled();
  });

  it("an existing key navigates with no dialog and no write", async () => {
    backend({ state: "existing", slug: "2026-12-10", block_id: "B0" });
    const d = deps(true);
    await runLinkAppend("n1", d);
    expect(d.ask).not.toHaveBeenCalled();
    expect(d.openExisting).toHaveBeenCalledWith("2026-12-10", "B0");
    expect(calls("deep_link_append_confirm")).toHaveLength(0);
    expect(calls("deep_link_append_cancel")).toHaveLength(0);
  });

  it("a deleted block opens the day, says so, and asks nothing", async () => {
    backend({ state: "trashed", date: "2026-12-10" });
    const d = deps(true);
    await runLinkAppend("n1", d);
    expect(d.ask).not.toHaveBeenCalled();
    expect(d.openDay).toHaveBeenCalledWith("2026-12-10");
    expect(d.notify).toHaveBeenCalledWith(
      expect.stringContaining("Restore it from Trash"),
    );
    expect(calls("deep_link_append_confirm")).toHaveLength(0);
  });

  it("reports an expired link instead of throwing", async () => {
    invoke.mockRejectedValue("This link expired, open it again.");
    const d = deps(true);
    await runLinkAppend("stale", d);
    expect(d.setError).toHaveBeenCalledWith(
      "This link expired, open it again.",
    );
    expect(d.ask).not.toHaveBeenCalled();
  });

  it("reports a failed write and lands nothing", async () => {
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "deep_link_append_status") return pending;
      throw new Error("disk full");
    });
    const d = deps(true);
    await runLinkAppend("n1", d);
    expect(d.setError).toHaveBeenCalledWith("disk full");
    expect(d.land).not.toHaveBeenCalled();
  });
});
