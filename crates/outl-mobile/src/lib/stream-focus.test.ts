import { createRoot, createSignal } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, PageView } from "@outl/shared/api/types";

const openExistingPage = vi.fn();
vi.mock("@outl/shared/api/graph", () => ({
  openExistingPage: (slug: string) => openExistingPage(slug),
}));

import { createStreamFocus, offerRefusedReply, replyRouter, type StreamFocusDeps } from "./stream-focus";

const block = (id: string, text: string): BlockNode => ({
  id,
  text,
  todo: null,
  tokens: [{ kind: "plain", value: text }],
  collapsed: false,
  properties: [],
  children: [],
});

const day = (slug: string, blocks: BlockNode[]): PageView =>
  ({
    page: { id: `id-${slug}`, slug, title: slug, kind: "journal" },
    outline: blocks,
    backlinks: [],
    backlinks_order: "newest",
  }) as unknown as PageView;

const TODAY = day("2026-12-06", [block("t1", "today")]);
const YESTERDAY = day("2026-12-05", [block("y1", "yesterday text")]);

function setup(opts: { editing?: string | null; dayViews?: Record<string, PageView> } = {}) {
  const [view, setView] = createSignal<PageView | null>(TODAY);
  const [editing, setEditing] = createSignal<string | null>(opts.editing ?? null);
  const calls = {
    openView: vi.fn((v: PageView) => setView(v)),
    applyView: vi.fn((v: PageView) => setView(v)),
    commitEdit: vi.fn(async () => true),
    startEdit: vi.fn(),
    toggleTodo: vi.fn(),
    onDayGone: vi.fn(),
    report: vi.fn(),
  };
  const deps: StreamFocusDeps = {
    view,
    editingId: editing,
    anchor: () => "2026-12-06",
    dayView: (slug) => (opts.dayViews ?? { "2026-12-05": YESTERDAY })[slug],
    ...calls,
  };
  let focus!: ReturnType<typeof createStreamFocus>;
  const dispose = createRoot((d) => {
    focus = createStreamFocus(deps, "2026-12-06");
    return d;
  });
  return { focus, calls, view, setEditing, dispose };
}

beforeEach(() => {
  openExistingPage.mockReset();
  openExistingPage.mockResolvedValue(YESTERDAY);
});

describe("createStreamFocus.activate", () => {
  it("tap_on_preview_focuses_that_day", () => {
    const { focus, calls, dispose } = setup();
    expect(focus.activate("2026-12-05", "y1", "edit")).toBe(true);
    expect(calls.openView).toHaveBeenCalledWith(YESTERDAY);
    expect(focus.focusedSlug()).toBe("2026-12-05");
    expect(calls.startEdit).toHaveBeenCalledWith("y1", "yesterday text");
    expect(openExistingPage).toHaveBeenCalledWith("2026-12-05");
    dispose();
  });

  it("the_day_that_lost_focus_keeps_what_it_showed", () => {
    const { focus, dispose } = setup();
    focus.activate("2026-12-05", "y1", "focus");
    expect(focus.snapshots().get("2026-12-06")?.outline[0].text).toBe("today");
    // Coming back removes the snapshot: the day is live again.
    focus.activate("2026-12-06", "t1", "edit");
    expect(focus.snapshots().has("2026-12-06")).toBe(false);
    dispose();
  });

  it("a_tap_on_the_focused_day_opens_nothing", () => {
    const { focus, calls, dispose } = setup();
    expect(focus.activate("2026-12-06", "t1", "edit")).toBe(true);
    expect(calls.openView).not.toHaveBeenCalled();
    expect(calls.startEdit).toHaveBeenCalledWith("t1", "today");
    expect(openExistingPage).not.toHaveBeenCalled();
    dispose();
  });

  it("a_day_with_nothing_loaded_does_not_move_focus", () => {
    const { focus, calls, dispose } = setup({ dayViews: {} });
    expect(focus.activate("2026-12-05", "y1", "edit")).toBe(false);
    expect(calls.openView).not.toHaveBeenCalled();
    expect(focus.focusedSlug()).toBe("2026-12-06");
    dispose();
  });

  it("toggling_a_todo_goes_through_the_new_focused_page", () => {
    const { focus, calls, view, dispose } = setup();
    focus.activate("2026-12-05", "y1", "toggle-todo");
    expect(calls.toggleTodo).toHaveBeenCalledWith("y1");
    expect(view()?.page.slug).toBe("2026-12-05");
    dispose();
  });

  it("an_open_draft_is_committed_before_the_swap", () => {
    const { focus, calls, dispose } = setup({ editing: "t1" });
    focus.activate("2026-12-05", "y1", "edit");
    expect(calls.commitEdit).toHaveBeenCalledTimes(1);
    dispose();
  });

  it("the_background_read_is_held_while_editing_and_lands_after", async () => {
    const fresh = day("2026-12-05", [block("y1", "yesterday text"), block("y2", "peer")]);
    openExistingPage.mockResolvedValue(fresh);
    const { focus, calls, setEditing, dispose } = setup();
    focus.activate("2026-12-05", "y1", "edit");
    setEditing("y1");
    await Promise.resolve();
    await Promise.resolve();
    expect(calls.applyView).not.toHaveBeenCalled();
    setEditing(null);
    expect(calls.applyView).toHaveBeenCalledWith(fresh);
    dispose();
  });

  it("a_day_deleted_by_a_peer_falls_back_to_the_anchor", async () => {
    openExistingPage.mockRejectedValueOnce(new Error("page not found: 2026-12-05"));
    openExistingPage.mockResolvedValueOnce(TODAY);
    const { focus, calls, dispose } = setup();
    focus.activate("2026-12-05", "y1", "focus");
    await vi.waitFor(() => expect(calls.onDayGone).toHaveBeenCalledWith("2026-12-05"));
    await vi.waitFor(() => expect(focus.focusedSlug()).toBe("2026-12-06"));
    expect(calls.report).toHaveBeenCalled();
    expect(calls.openView).toHaveBeenLastCalledWith(TODAY);
    dispose();
  });
});

describe("a reply that landed after focus moved", () => {
  it("a_saved_edit_reaches_the_preview_of_the_day_it_left", () => {
    const { focus, dispose } = setup();
    focus.activate("2026-12-05", "y1", "focus");
    expect(focus.snapshots().get("2026-12-06")?.outline[0].text).toBe("today");
    // The commit that was in flight as focus left comes back with the edit.
    offerRefusedReply(day("2026-12-06", [block("t1", "today world")]));
    expect(focus.snapshots().get("2026-12-06")?.outline[0].text).toBe("today world");
    dispose();
  });

  it("reply_router_applies_on_the_open_page_and_hands_any_other_to_the_stream", () => {
    const { focus, dispose } = setup();
    focus.activate("2026-12-05", "y1", "focus");
    const applied: PageView[] = [];
    let open = "id-2026-12-05";
    const route = replyRouter(() => open, (v) => applied.push(v));
    const yesterday = day("2026-12-05", [block("y1", "kept")]);
    route("id-2026-12-05", yesterday);
    expect(applied).toEqual([yesterday]);
    route("id-2026-12-06", day("2026-12-06", [block("t1", "late save")]));
    expect(applied).toHaveLength(1);
    expect(focus.snapshots().get("2026-12-06")?.outline[0].text).toBe("late save");
    dispose();
  });

  it("a_reply_for_a_day_that_was_never_a_preview_invents_nothing", () => {
    const { focus, dispose } = setup();
    offerRefusedReply(day("2026-11-01", [block("x", "x")]));
    expect(focus.snapshots().has("2026-11-01")).toBe(false);
    dispose();
  });

  it("a_reload_refreshes_the_previews_that_lost_focus", async () => {
    const { focus, dispose } = setup();
    focus.activate("2026-12-05", "y1", "focus");
    openExistingPage.mockResolvedValue(day("2026-12-06", [block("t1", "peer edit")]));
    await focus.refreshSnapshots("2026-12-05");
    expect(focus.snapshots().get("2026-12-06")?.outline[0].text).toBe("peer edit");
    dispose();
  });
});
