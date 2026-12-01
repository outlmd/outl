import { afterEach, describe, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";

import type { BlockNode, PageView } from "@outl/shared/api/types";
import { detectSlashContext } from "@outl/shared/autocomplete";

const commands = vi.hoisted(() => ({ resolveInsertCommand: vi.fn() }));
vi.mock("@outl/shared/api/commands", () => commands);

const keeper = vi.hoisted(() => ({
  armKeyboard: vi.fn(() => true),
  releaseKeyboard: vi.fn(),
  takeArmedText: vi.fn(() => ""),
}));
vi.mock("../lib/keyboard-keeper", () => keeper);

import { type DatePickDeps, calendarRoute, createDatePick } from "./Journal.date-pick";

/**
 * The `/date` sheet: leaving the block to pick a day, and coming back
 * into it with the link at the caret.
 *
 * The rules that only a device would otherwise catch: the token is gone
 * before the sheet opens, the block is committed explicitly (an iOS
 * sheet does not blur the textarea), the keyboard is raised inside the
 * tap (before any await), and every abort gives it back.
 */

function block(id: string, text: string): BlockNode {
  return { id, text, todo: null, collapsed: false, children: [] } as unknown as BlockNode;
}

function harness(text: string, over: Partial<DatePickDeps> = {}) {
  let outline = [block("b1", text)];
  const deps: DatePickDeps = {
    view: () => ({ outline }) as unknown as PageView,
    setDraft: vi.fn(),
    commitEdit: vi.fn(async () => true),
    openAt: vi.fn(),
    setError: vi.fn(),
    editingId: () => null,
    closeCalendar: vi.fn(),
    todaySlug: () => "2026-11-18",
    ...over,
  };
  let dispose!: () => void;
  const pick = createRoot((d) => {
    dispose = d;
    return createDatePick(deps);
  });
  return {
    deps,
    pick,
    dispose,
    /** What the commit persisted, as the next view would carry it. */
    persist: (t: string) => (outline = [block("b1", t)]),
    gone: () => (outline = []),
  };
}

/** A textarea holding `value` with the caret right after `/date`. */
function typed(value: string) {
  const el = document.createElement("textarea");
  document.body.appendChild(el);
  el.value = value;
  const caret = value.indexOf("/date") + "/date".length;
  el.setSelectionRange(caret, caret);
  const ctx = detectSlashContext(value, caret);
  if (!ctx) throw new Error("no slash");
  return { el, ctx };
}

afterEach(() => {
  vi.clearAllMocks();
  document.body.innerHTML = "";
});

describe("createDatePick — opening", () => {
  it("removes the token and commits before the sheet opens", async () => {
    const h = harness("ab");
    const order: string[] = [];
    (h.deps.setDraft as ReturnType<typeof vi.fn>).mockImplementation(() => order.push("strip"));
    (h.deps.commitEdit as ReturnType<typeof vi.fn>).mockImplementation(async () => {
      order.push("commit");
      expect(h.pick.open()).toBe(false);
      return true;
    });
    const t = typed("a /date b");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    expect(t.el.value).toBe("a  b");
    expect(order).toEqual(["strip", "commit"]);
    expect(h.deps.closeCalendar).toHaveBeenCalled();
    expect(h.pick.open()).toBe(true);
    h.dispose();
  });

  it("stays closed when the commit fails, and gives the field back", async () => {
    const h = harness("x", { commitEdit: vi.fn(async () => false) });
    const t = typed("x /date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    expect(h.pick.open()).toBe(false);
    expect(t.el.readOnly).toBe(false);
    h.dispose();
  });

  it("takes no keystrokes while the commit is in flight", async () => {
    // `commitEdit` sends the draft it read before its await and then
    // unmounts the field: a letter typed meanwhile would vanish unsaid.
    let readOnlyDuringCommit: boolean | null = null;
    const t = typed("x /date");
    const h = harness("x", {
      commitEdit: vi.fn(async () => {
        readOnlyDuringCommit = t.el.readOnly;
        return true;
      }),
    });
    await h.pick.begin("b1", t.el, t.ctx, "date");
    expect(readOnlyDuringCommit).toBe(true);
    h.dispose();
  });

  it("refuses before today is known, rather than open on 1970", async () => {
    const h = harness("x", { todaySlug: () => null });
    const t = typed("x /date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    expect(h.deps.setError).toHaveBeenCalledWith(expect.stringContaining("today"));
    expect(h.deps.commitEdit).not.toHaveBeenCalled();
    expect(h.pick.open()).toBe(false);
    h.dispose();
  });
});

describe("createDatePick — picking", () => {
  it("splices the link mid-text and reopens the block after it", async () => {
    commands.resolveInsertCommand.mockResolvedValue("[[2026-12-08]]");
    const h = harness("");
    const t = typed("see /date later");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    h.persist("see  later");
    await h.pick.pick("2026-12-08");
    expect(commands.resolveInsertCommand).toHaveBeenCalledWith("date", "2026-12-08");
    expect(h.deps.openAt).toHaveBeenCalledWith("b1", "see [[2026-12-08]] later", 18);
    expect(h.pick.open()).toBe(false);
    h.dispose();
  });

  it("counts the caret in codepoints, so an emoji before it does not shift it", async () => {
    commands.resolveInsertCommand.mockResolvedValue("[[2026-12-08]]");
    const h = harness("");
    const t = typed("🎉 /date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    h.persist("🎉 ");
    await h.pick.pick("2026-12-08");
    expect(h.deps.openAt).toHaveBeenCalledWith("b1", "🎉 [[2026-12-08]]", 16);
    h.dispose();
  });

  it("raises the keyboard before the first await", async () => {
    let resolve!: (v: string) => void;
    commands.resolveInsertCommand.mockReturnValue(new Promise((r) => (resolve = r)));
    const h = harness("");
    const t = typed("/date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    h.persist("");
    const done = h.pick.pick("2026-12-08");
    expect(keeper.armKeyboard).toHaveBeenCalledTimes(1);
    expect(h.deps.openAt).not.toHaveBeenCalled();
    resolve("[[2026-12-08]]");
    await done;
    expect(h.deps.openAt).toHaveBeenCalled();
    h.dispose();
  });

  it("carries what was typed during the round-trip in after the link", async () => {
    commands.resolveInsertCommand.mockResolvedValue("[[2026-12-08]]");
    keeper.takeArmedText.mockReturnValueOnce(" ok");
    const h = harness("");
    const t = typed("/date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    h.persist("");
    await h.pick.pick("2026-12-08");
    expect(h.deps.openAt).toHaveBeenCalledWith("b1", "[[2026-12-08]] ok", 17);
    h.dispose();
  });

  it("gives the keyboard back when the resolve fails", async () => {
    commands.resolveInsertCommand.mockRejectedValue(new Error("bad date"));
    const h = harness("");
    const t = typed("/date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    await h.pick.pick("2026-12-08");
    expect(keeper.releaseKeyboard).toHaveBeenCalled();
    expect(h.deps.setError).toHaveBeenCalledWith("bad date");
    expect(h.deps.openAt).not.toHaveBeenCalled();
    h.dispose();
  });

  it("drops a pick whose resolve lands after the user entered another block", async () => {
    // `openAt` is `startEdit`: running it now would replace the draft
    // the user is typing in the other block.
    let resolve!: (v: string) => void;
    commands.resolveInsertCommand.mockReturnValue(new Promise((r) => (resolve = r)));
    let editing: string | null = null;
    const h = harness("", { editingId: () => editing });
    const t = typed("/date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    h.persist("");
    const done = h.pick.pick("2026-12-08");
    editing = "b2";
    resolve("[[2026-12-08]]");
    await done;
    expect(h.deps.openAt).not.toHaveBeenCalled();
    expect(keeper.releaseKeyboard).toHaveBeenCalled();
    h.dispose();
  });

  it("drops a pick whose resolve lands after a second /date began", async () => {
    let resolve!: (v: string) => void;
    commands.resolveInsertCommand.mockReturnValue(new Promise((r) => (resolve = r)));
    const h = harness("");
    const t = typed("/date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    h.persist("");
    const done = h.pick.pick("2026-12-08");
    const t2 = typed("/date");
    await h.pick.begin("b1", t2.el, t2.ctx, "date");
    resolve("[[2026-12-08]]");
    await done;
    expect(h.deps.openAt).not.toHaveBeenCalled();
    expect(h.pick.open()).toBe(true);
    h.dispose();
  });

  it("gives the keyboard back when the block is gone", async () => {
    commands.resolveInsertCommand.mockResolvedValue("[[2026-12-08]]");
    const h = harness("");
    const t = typed("/date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    h.gone();
    await h.pick.pick("2026-12-08");
    expect(keeper.releaseKeyboard).toHaveBeenCalled();
    expect(h.deps.openAt).not.toHaveBeenCalled();
    h.dispose();
  });
});

describe("createDatePick — cancelling", () => {
  it("reopens the block at the caret, without the token", async () => {
    const h = harness("");
    const t = typed("ab /date cd");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    h.persist("ab  cd");
    h.pick.cancel();
    expect(keeper.armKeyboard).toHaveBeenCalled();
    expect(h.deps.openAt).toHaveBeenCalledWith("b1", "ab  cd", 3);
    expect(h.pick.open()).toBe(false);
    h.dispose();
  });

  it("does nothing to a block that is gone", async () => {
    const h = harness("");
    const t = typed("/date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    h.gone();
    h.pick.cancel();
    expect(keeper.armKeyboard).not.toHaveBeenCalled();
    expect(h.deps.openAt).not.toHaveBeenCalled();
    h.dispose();
  });
});

describe("calendarRoute", () => {
  it("routes the one calendar between navigating and inserting", async () => {
    const h = harness("");
    const nav = { open: () => false, close: vi.fn(), pick: vi.fn(), selected: () => "2026-11-01" };
    const route = calendarRoute(h.pick, nav);
    expect(route.open).toBe(false);
    expect(route.selectedSlug).toBe("2026-11-01");
    route.onPick("2026-11-02");
    expect(nav.pick).toHaveBeenCalledWith("2026-11-02");

    const t = typed("/date");
    await h.pick.begin("b1", t.el, t.ctx, "date");
    expect(route.open).toBe(true);
    expect(route.title).toBe("Insert a date");
    // Inserting opens on today, not on the day being viewed.
    expect(route.selectedSlug).toBeNull();
    route.onClose();
    expect(nav.close).not.toHaveBeenCalled();
    expect(route.open).toBe(false);
    h.dispose();
  });
});
