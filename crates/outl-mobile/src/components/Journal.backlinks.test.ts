/**
 * The host half of editing a backlink: what happens to the card once a
 * commit on another page has landed.
 *
 * The rule under test is that the rows are **swapped in place**. The
 * card is fed by an `O(blocks-in-workspace)` scan and `Journal` hands
 * `undefined` down while the resource is loading, so re-running the
 * resource would unmount the section the user just typed into for the
 * length of that scan — the one thing a commit must not do to the
 * section it commits from.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageBacklinks, PageMeta, PageView } from "@outl/shared/api/types";

import { hydrateSectionFolds } from "@outl/shared/section-fold";

import { haptic } from "../lib/haptics";
import { createBacklinkCard } from "./Journal.backlinks";

vi.mock("@outl/shared/section-fold", () => ({
  hydrateSectionFolds: vi.fn(),
}));

vi.mock("../lib/haptics", () => ({ haptic: vi.fn() }));

const commands = vi.hoisted(() => ({
  pageBacklinks: vi.fn(),
  setBacklinksOrder: vi.fn(),
  setBacklinksFilter: vi.fn(),
}));
vi.mock("@outl/shared/api/commands", () => commands);
vi.mock("@outl/shared/api/backlinks", () => ({
  setBacklinksFilter: commands.setBacklinksFilter,
}));

const reply = { backlinks: [], backlinks_order: "newest" } as unknown as PageBacklinks;

function card(
  over: {
    order?: "newest" | "oldest";
    view?: PageView | null;
    openPageId?: string;
    shown?: PageBacklinks | null;
  } = {},
) {
  const mutate = vi.fn();
  const onError = vi.fn();
  const onNotice = vi.fn();
  const onUndoable = vi.fn();
  const applyView = vi.fn();
  let viewNow: PageView | null | undefined = over.view;
  let shownNow = over.shown;
  const api = createBacklinkCard({
    view: () =>
      viewNow === undefined
        ? ({
            page: { id: over.openPageId ?? "open-page", slug: "journal" },
          } as unknown as PageView)
        : viewNow,
    backlinks: () =>
      shownNow === null
        ? undefined
        : (shownNow ??
          ({ backlinks_order: over.order ?? "newest" } as unknown as PageBacklinks)),
    mutate,
    applyView,
    onError,
    onNotice,
    onUndoable,
  });
  const navigateTo = (slug: string) => {
    viewNow = { page: { id: "other", slug } } as unknown as PageView;
  };
  const setShown = (next: PageBacklinks) => {
    shownNow = next;
  };
  return { api, mutate, applyView, onError, onNotice, onUndoable, navigateTo, setShown };
}

/** What a mutation through a backlink row reports back. */
const commit = (sourcePageId = "p1") => ({
  sourcePageId,
  view: { page: { id: sourcePageId, slug: "other" } } as unknown as PageView,
});

const tick = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  vi.clearAllMocks();
});

describe("the backlinks card after a commit through one of its rows", () => {
  it("swaps fresh rows in rather than re-running the resource", async () => {
    commands.pageBacklinks.mockResolvedValue(reply);
    const c = card();

    await c.api.committed(commit());

    expect(commands.pageBacklinks).toHaveBeenCalledWith("journal");
    expect(c.mutate).toHaveBeenCalledWith(reply);
  });

  it("says so when the re-ask fails", async () => {
    commands.pageBacklinks.mockRejectedValue(new Error("workspace not loaded"));
    const c = card();

    await c.api.committed(commit());

    // The write landed, so the card now describes the graph as it was
    // before it. Stale rows with nothing said is the defect.
    expect(c.mutate).not.toHaveBeenCalled();
    expect(c.onError).toHaveBeenCalledWith("workspace not loaded");
  });

  it("asks for nothing while no page is open", async () => {
    const c = card({ view: null });

    await c.api.committed(commit());

    expect(commands.pageBacklinks).not.toHaveBeenCalled();
  });

  it("resolves only once the fresh rows are in", async () => {
    let landScan: (r: PageBacklinks) => void = () => {};
    commands.pageBacklinks.mockReturnValue(
      new Promise<PageBacklinks>((resolve) => (landScan = resolve)),
    );
    const c = card();
    let settled = false;

    void c.api.committed(commit()).then(() => (settled = true));
    await tick();

    // The section awaits this to decide when to close its editor. A
    // fire-and-forget `committed` is what let the row render its
    // pre-edit tokens in the gap.
    expect(settled).toBe(false);
    landScan(reply);
    await tick();
    expect(settled).toBe(true);
  });

  it("clears a stale refusal once a re-ask succeeds", async () => {
    commands.pageBacklinks.mockResolvedValue(reply);
    const c = card();

    await c.api.committed(commit());

    // `withError` clears the previous message before it runs, and the
    // toast this feeds is the same one. Without it a refusal outlives
    // every later success.
    expect(c.onError).toHaveBeenCalledWith(null);
  });
});

/**
 * Whether a cross-page reply may be installed as the open page's view
 * is `backlinkCommitPlan`'s answer, and this is the only place that
 * holds both page ids — which is why the section reports the fact and
 * decides nothing about it.
 */
describe("what a cross-page reply is allowed to touch", () => {
  it("does not install a reply describing another page", async () => {
    commands.pageBacklinks.mockResolvedValue(reply);
    const c = card({ openPageId: "open-page" });

    await c.api.committed(commit("p1"));

    // Installing it would replace the outline the user is reading
    // with someone else's.
    expect(c.applyView).not.toHaveBeenCalled();
    expect(c.mutate).toHaveBeenCalledWith(reply);
  });

  it("installs it when the backlink cites the open page", async () => {
    commands.pageBacklinks.mockResolvedValue(reply);
    const c = card({ openPageId: "p1" });
    const landed = commit("p1");

    await c.api.committed(landed);

    // A page can cite itself, and discarding the reply there drops a
    // genuine refresh of the outline.
    expect(c.applyView).toHaveBeenCalledWith(landed.view);
  });
});

/**
 * The sibling created *above* a citing row cites nothing, so it is a
 * backlink of no page and no row here will ever render it. Saying where
 * it went is the whole affordance — but only when it went somewhere
 * else, which is why the sentence is composed here rather than in the
 * section: this is the only place that knows both page ids. "Below"
 * makes the citing block's first child, which the re-ask draws.
 */
describe("saying where a created block landed", () => {
  const created = (sourcePageId: string) => ({
    ...commit(sourcePageId),
    created: {
      page: { id: sourcePageId, title: "Monday" } as PageMeta,
      side: "above" as const,
      depth: 0,
    },
  });

  it("names the page and the route back to it", async () => {
    commands.pageBacklinks.mockResolvedValue(reply);
    const c = card({ openPageId: "open-page" });

    await c.api.committed(created("p1"));

    expect(c.onNotice).toHaveBeenCalledWith(
      expect.stringContaining("Monday"),
    );
    expect(c.onNotice).toHaveBeenCalledWith(
      expect.stringContaining("to type in it"),
    );
  });

  it("says nothing when the page cites itself", async () => {
    commands.pageBacklinks.mockResolvedValue(reply);
    const c = card({ openPageId: "p1" });

    await c.api.committed(created("p1"));

    // The new block is in the outline on screen, so "open Monday to
    // type in it" would be a lie — the user is already there.
    expect(c.onNotice).not.toHaveBeenCalled();
    expect(c.applyView).toHaveBeenCalled();
  });

  it("says nothing for a block created below, which the re-ask draws", async () => {
    commands.pageBacklinks.mockResolvedValue(reply);
    const c = card({ openPageId: "open-page" });
    const below = created("p1");

    await c.api.committed({
      ...below,
      created: { ...below.created, side: "below" },
    });

    // `o` on a citing row makes its first child, drawn under the
    // reference with its editor open: "no row here shows it" would be
    // false about the row the user is typing in.
    expect(c.onNotice).not.toHaveBeenCalled();
  });

  it("stays quiet for a mutation that created nothing", async () => {
    commands.pageBacklinks.mockResolvedValue(reply);
    const c = card();

    await c.api.committed(commit("p1"));

    expect(c.onNotice).not.toHaveBeenCalled();
  });
});

/**
 * **Both callbacks land on one signal in production**, and that is the
 * thing under test here.
 *
 * `Journal.tsx` wires `onError: (m) => setError(m)` *and*
 * `onNotice: (m) => setError(m)` — one toast is this client's whole
 * message channel. So a test that hands them two separate spies has
 * tested a system that does not ship: it cannot see `reload`'s
 * `onError(null)` (which clears a stale refusal before the re-ask, and
 * runs synchronously, before its first `await`) wiping a notice written
 * a line earlier, in the same tick, before the toast ever renders.
 *
 * Third time on this branch a test passed by mocking apart the thing it
 * was checking. The shape to copy is this one: mirror the wiring, then
 * assert on what the user would actually be left looking at.
 */
describe("the notice survives the channel it shares with refusals", () => {
  /** One signal, both callbacks — exactly `Journal.tsx`'s wiring. */
  function sharedToastCard(openPageId: string) {
    let toast: string | null = null;
    const api = createBacklinkCard({
      view: () =>
        ({ page: { id: openPageId, slug: "journal" } }) as unknown as PageView,
      backlinks: () => reply,
      mutate: vi.fn(),
      applyView: vi.fn(),
      onError: (m) => (toast = m),
      onNotice: (m) => (toast = m),
      onUndoable: (m) => (toast = m),
    });
    return { api, toast: () => toast };
  }

  const created = {
    sourcePageId: "p1",
    view: {} as unknown as PageView,
    created: {
      page: { id: "p1", title: "Monday" } as PageMeta,
      side: "above" as const,
      depth: 0,
    },
  };

  it("is still on screen once committed resolves", async () => {
    commands.pageBacklinks.mockResolvedValue(reply);
    const c = sharedToastCard("open-page");

    await c.api.committed(created);

    // The create happened on another page and nothing here will ever
    // show the new block, so this sentence is the entire affordance.
    expect(c.toast()).toContain("Monday");
  });

  it("yields to a refusal from the re-ask, which is the more urgent one", async () => {
    commands.pageBacklinks.mockRejectedValue(new Error("workspace not loaded"));
    const c = sharedToastCard("open-page");

    await c.api.committed(created);

    // One channel, so one message: the card is now stale, which the
    // user has to know before they trust the rows in front of them.
    expect(c.toast()).toBe("workspace not loaded");
  });
});

describe("the card's direction toggle", () => {
  it("flips newest to oldest and keeps the rows up", async () => {
    commands.setBacklinksOrder.mockResolvedValue(reply);
    const c = card({ order: "newest" });

    c.api.toggleOrder();
    await tick();

    expect(commands.setBacklinksOrder).toHaveBeenCalledWith(
      "oldest",
      "journal",
    );
    expect(c.mutate).toHaveBeenCalledWith(reply);
  });

  it("flips oldest back to newest", async () => {
    commands.setBacklinksOrder.mockResolvedValue(reply);
    const c = card({ order: "oldest" });

    c.api.toggleOrder();
    await tick();

    expect(commands.setBacklinksOrder).toHaveBeenCalledWith(
      "newest",
      "journal",
    );
  });
});

describe("the direction toggle", () => {
  it("resolves only once the re-sorted rows are in", async () => {
    // The card holds its one-write guard for as long as this promise, so
    // a toggle that returns early releases it mid re-ask.
    let land: (r: PageBacklinks) => void = () => {};
    commands.setBacklinksOrder.mockImplementation(
      () => new Promise<PageBacklinks>((resolve) => (land = resolve)),
    );
    const c = card();
    let settled = false;
    const done = Promise.resolve(c.api.toggleOrder()).then(() => {
      settled = true;
    });
    await tick();
    expect(settled).toBe(false);
    expect(c.mutate).not.toHaveBeenCalled();

    land(reply);
    await done;
    expect(c.mutate).toHaveBeenCalledWith(reply);
  });
});


const clause = (slug: string, exclude = false) => ({
  facet: { kind: "page" as const, slug, label: slug, page_id: null },
  exclude,
});
const withFilter = (clauses: ReturnType<typeof clause>[], order = "newest") =>
  ({
    backlinks: [],
    backlinks_order: order,
    backlinks_filter: { clauses },
    saved_backlinks_filter: { clauses },
  }) as unknown as PageBacklinks;
const viewOf = (
  clauses: ReturnType<typeof clause>[] | null,
  order = "newest",
  slug = "journal",
) =>
  ({
    page: { id: "open-page", slug },
    backlinks_order: order,
    saved_backlinks_filter: clauses === null ? null : { clauses },
    section_folds: { backlinks: false, nested_pages: true, namespace_mentions: true },
  }) as unknown as PageView;
const ticket = { counter: 0, pending: false };

describe("removing a filter clause on the phone", () => {
  it("sends_the_screen_as_base_and_the_edit_as_filter_then_offers_undo", async () => {
    const shown = withFilter([clause("a"), clause("b")]);
    const answer = withFilter([clause("b")]);
    commands.setBacklinksFilter.mockResolvedValue(answer);
    const c = card({ shown });

    await c.api.removeFilterClause(0);

    expect(commands.setBacklinksFilter).toHaveBeenCalledWith(
      "journal",
      shown.backlinks_filter,
      { clauses: [clause("b")] },
    );
    expect(c.mutate).toHaveBeenCalledWith(answer);
    expect(c.onUndoable).toHaveBeenCalledWith("Filter removed.", expect.any(Function));
  });

  it("undo_sends_the_previous_filter_against_the_reply_now_on_screen", async () => {
    const shown = withFilter([clause("a"), clause("b")]);
    commands.setBacklinksFilter.mockResolvedValue(withFilter([clause("b")]));
    const c = card({ shown });
    await c.api.removeFilterClause(0);
    const undo = c.onUndoable.mock.calls[0][1] as () => void;
    // The × landed: the screen now shows the answer.
    const afterRemove = withFilter([clause("b")]);
    c.setShown(afterRemove);

    commands.setBacklinksFilter.mockClear();
    undo();
    await tick();

    expect(commands.setBacklinksFilter).toHaveBeenCalledWith(
      "journal",
      afterRemove.backlinks_filter,
      shown.backlinks_filter,
    );
    expect(c.api.actionLabel(undo)).toBe("Undo");
    // Not "Retry": undefined keeps the Toast's own default, which pins.
    expect(c.api.actionLabel(() => {})).toBeUndefined();
    expect(c.api.actionLabel(null)).toBeUndefined();
  });

  it("undo_re_adds_only_the_removed_clause_to_what_is_on_screen_now", async () => {
    const shown = withFilter([clause("a"), clause("b")]);
    commands.setBacklinksFilter.mockResolvedValue(withFilter([clause("b")]));
    const c = card({ shown });
    await c.api.removeFilterClause(0);
    const undo = c.onUndoable.mock.calls[0][1] as () => void;

    // A peer removed "b" and the quiet refetch put that on screen.
    const now = withFilter([]);
    c.setShown(now);
    commands.setBacklinksFilter.mockClear();
    undo();
    await tick();

    expect(commands.setBacklinksFilter).toHaveBeenCalledWith(
      "journal",
      now.backlinks_filter,
      { clauses: [clause("a")] },
    );
  });

  it("a_refused_write_says_so_and_offers_no_undo", async () => {
    commands.setBacklinksFilter.mockRejectedValue(new Error("changed while saving"));
    const c = card({ shown: withFilter([clause("a")]) });
    await c.api.removeFilterClause(0);
    expect(c.onError).toHaveBeenCalledWith("changed while saving");
    expect(c.onUndoable).not.toHaveBeenCalled();
  });
});

describe("a reopened view against the reply on screen", () => {
  it("a_changed_saved_filter_refetches_once", async () => {
    commands.pageBacklinks.mockResolvedValue(withFilter([clause("a")]));
    const c = card({ shown: withFilter([]) });
    await c.api.viewPrefsArrived(viewOf([clause("a")]), ticket);
    expect(commands.pageBacklinks).toHaveBeenCalledTimes(1);
    expect(c.mutate).toHaveBeenCalledTimes(1);
  });

  it("ten_unchanged_polls_refetch_nothing", async () => {
    const c = card({ shown: withFilter([clause("a")]) });
    for (let i = 0; i < 10; i++) await c.api.viewPrefsArrived(viewOf([clause("a")]), ticket);
    expect(commands.pageBacklinks).not.toHaveBeenCalled();
  });

  it("a_view_that_did_not_read_the_filter_refetches_nothing", async () => {
    const c = card({ shown: withFilter([clause("a")]) });
    await c.api.viewPrefsArrived(viewOf(null), ticket);
    expect(commands.pageBacklinks).not.toHaveBeenCalled();
  });

  it("a_changed_order_refetches", async () => {
    commands.pageBacklinks.mockResolvedValue(withFilter([], "oldest"));
    const c = card({ shown: withFilter([], "newest") });
    await c.api.viewPrefsArrived(viewOf([], "oldest"), ticket);
    expect(commands.pageBacklinks).toHaveBeenCalledTimes(1);
  });

  it("no_reply_on_screen_yet_asks_nothing", async () => {
    const c = card({ shown: null });
    await c.api.viewPrefsArrived(viewOf([clause("a")]), ticket);
    expect(commands.pageBacklinks).not.toHaveBeenCalled();
  });

  it("the_folds_hydrate_even_when_nothing_else_moved", async () => {
    const c = card({ shown: withFilter([]) });
    const v = viewOf([]);
    await c.api.viewPrefsArrived(v, ticket);
    expect(hydrateSectionFolds).toHaveBeenCalledWith(v.section_folds, ticket);
  });

  it("a_refetch_that_lands_after_navigation_is_dropped", async () => {
    let land: (r: PageBacklinks) => void = () => {};
    commands.pageBacklinks.mockReturnValue(new Promise<PageBacklinks>((r) => (land = r)));
    const c = card({ shown: withFilter([]) });
    const pending = c.api.viewPrefsArrived(viewOf([clause("a")]), ticket);
    await tick();
    c.navigateTo("another-page");
    land(withFilter([clause("a")]));
    await pending;
    expect(c.mutate).not.toHaveBeenCalled();
  });

  it("a_poll_refetch_waits_for_an_in_flight_removal", async () => {
    let finish: (r: PageBacklinks) => void = () => {};
    commands.setBacklinksFilter.mockReturnValue(new Promise<PageBacklinks>((r) => (finish = r)));
    const c = card({ shown: withFilter([clause("a"), clause("b")]) });
    const removal = c.api.removeFilterClause(0);
    await tick();

    await c.api.viewPrefsArrived(viewOf([clause("a"), clause("b"), clause("c")]), ticket);
    expect(commands.pageBacklinks).not.toHaveBeenCalled();

    finish(withFilter([clause("b")]));
    await removal;
    await tick();
    // The write's reply is what is on screen in a real host; the fixture's
    // screen did not move, so the owed look finds the view still differs
    // and asks exactly once.
    expect(commands.pageBacklinks).toHaveBeenCalledTimes(1);
  });

  it("the_quiet_refetch_keeps_the_toast_and_does_not_buzz", async () => {
    commands.pageBacklinks.mockRejectedValue(new Error("busy"));
    const c = card({ shown: withFilter([]) });
    await c.api.viewPrefsArrived(viewOf([clause("a")]), ticket);
    expect(c.onError).not.toHaveBeenCalled();
    expect(haptic).not.toHaveBeenCalled();
    expect(c.mutate).not.toHaveBeenCalled();
  });
});
