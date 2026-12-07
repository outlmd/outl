/**
 * The filter's client half: optimistic, serialized, latest wins.
 *
 * What this pins is the ordering around `set_backlinks_filter`, because
 * the backend writes the stored filter inside the command: two sets in
 * flight at once could land out of order, and the answer on screen would
 * then disagree with the file.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setBacklinksFilter } from "@outl/shared/api/backlinks";
import { pageBacklinks, setBacklinksOrder } from "@outl/shared/api/commands";
import { EMPTY_BACKLINK_FILTER } from "@outl/shared/backlink-filter";
import type { BacklinkFilter, PageBacklinks } from "@outl/shared/api/backlinks";
import type { Backlink, PageMeta } from "@outl/shared/api/types";

vi.mock("@outl/shared/api/backlinks", () => ({ setBacklinksFilter: vi.fn() }));
vi.mock("@outl/shared/api/commands", () => ({
  pageBacklinks: vi.fn(),
  setBacklinksOrder: vi.fn(),
}));

import { emptyBacklinks, toggleBacklinksOrder, trackBacklinks } from "./backlinks-fetch";
import {
  backlinksFilter,
  backlinksTotal,
  changeBacklinksFilter,
  filterSetInFlight,
  resetBacklinksFilter,
} from "./backlinks-filter";
import { appState, setAppState, setOutline } from "./store";

const text = (query: string, exclude = false) => ({
  facet: { kind: "text" as const, query },
  exclude,
});
const filterOf = (...q: string[]): BacklinkFilter => ({
  clauses: q.map((x) => text(x)),
});

function page(slug: string): PageMeta {
  return { id: `id-${slug}`, slug, title: slug, kind: "page" } as PageMeta;
}

function row(id: string): Backlink {
  return {
    block_id: id,
    todo: null,
    ancestors: [],
    source_page: { id: "p", slug: "other", title: "other", kind: "page" },
    source_block: {
      id,
      text: "cite",
      todo: null,
      tokens: [],
      collapsed: false,
      properties: [],
      children: [],
    },
    source_block_path: [],
  } as unknown as Backlink;
}

function reply(ids: string[], filter: BacklinkFilter, total = 10): PageBacklinks {
  return {
    backlinks: ids.map(row),
    backlinks_order: "newest",
    backlinks_filter: filter,
    backlinks_total: total,
    namespace_children: [],
    namespace_backlinks: [],
    namespace_backlinks_total: 0,
  } as unknown as PageBacklinks;
}

function deferred() {
  let settle: (r: PageBacklinks) => void = () => {};
  let fail: (e: unknown) => void = () => {};
  const promise = new Promise<PageBacklinks>((resolve, reject) => {
    settle = resolve;
    fail = reject;
  });
  return { promise, settle, fail };
}

function flush(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

const ids = () => appState.backlinks.map((b) => b.block_id);

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(pageBacklinks).mockResolvedValue(reply([], EMPTY_BACKLINK_FILTER));
  setAppState({
    page: page("project"),
    backlinks: [] as Backlink[],
    backlinksLoading: false,
    selectedBlockId: null,
    selectedBacklinkBlockId: null,
    editingBacklink: null,
    lastError: null,
  });
  resetBacklinksFilter();
});

afterEach(async () => {
  await flush();
  expect(filterSetInFlight(), "a set was left in flight").toBe(false);
});

describe("changes are optimistic and serialized", () => {
  it("two_quick_filter_clicks_keep_both_clauses", async () => {
    const first = deferred();
    const second = deferred();
    vi.mocked(setBacklinksFilter)
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);

    // The second click builds on what the first left on screen, before
    // any reply: this is the whole reason the signal is optimistic.
    changeBacklinksFilter(filterOf("a"));
    changeBacklinksFilter({
      clauses: [...backlinksFilter().clauses, text("b")],
    });

    expect(backlinksFilter().clauses).toHaveLength(2);
    expect(setBacklinksFilter).toHaveBeenCalledTimes(1);

    first.settle(reply(["x"], filterOf("a")));
    await flush();
    expect(setBacklinksFilter).toHaveBeenCalledTimes(2);
    expect(vi.mocked(setBacklinksFilter).mock.calls[1][2].clauses).toHaveLength(2);

    second.settle(reply(["y"], filterOf("a", "b"), 12));
    await flush();

    expect(backlinksFilter().clauses).toHaveLength(2);
    expect(backlinksTotal()).toBe(12);
    expect(ids()).toEqual(["y"]);
  });

  it("an_older_set_reply_landing_late_is_dropped", async () => {
    const first = deferred();
    const second = deferred();
    vi.mocked(setBacklinksFilter)
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);

    changeBacklinksFilter(filterOf("a"));
    changeBacklinksFilter(filterOf("a", "b"));
    first.settle(reply(["older"], filterOf("a"), 5));
    await flush();

    // The first reply is not the filter on screen: it must not repaint
    // the chips, the total or the rows.
    expect(ids()).toEqual([]);
    expect(backlinksTotal()).toBe(0);
    expect(backlinksFilter().clauses).toHaveLength(2);

    second.settle(reply(["newer"], filterOf("a", "b"), 7));
    await flush();
    expect(ids()).toEqual(["newer"]);
  });

  it("sets_go_out_one_at_a_time_latest_wins", async () => {
    const first = deferred();
    vi.mocked(setBacklinksFilter)
      .mockReturnValueOnce(first.promise)
      .mockResolvedValue(reply(["last"], filterOf("d")));

    changeBacklinksFilter(filterOf("a"));
    changeBacklinksFilter(filterOf("b"));
    changeBacklinksFilter(filterOf("c"));
    changeBacklinksFilter(filterOf("d"));
    expect(setBacklinksFilter).toHaveBeenCalledTimes(1);

    first.settle(reply(["first"], filterOf("a")));
    await flush();

    // b and c were superseded before they went out.
    expect(setBacklinksFilter).toHaveBeenCalledTimes(2);
    expect(vi.mocked(setBacklinksFilter).mock.calls[1][2]).toEqual(filterOf("d"));
    expect(ids()).toEqual(["last"]);
  });

  it("a_failed_set_reports_and_reasks_the_rows", async () => {
    vi.mocked(setBacklinksFilter).mockRejectedValueOnce(new Error("disk full"));
    vi.mocked(pageBacklinks).mockResolvedValue(
      reply(["stored"], EMPTY_BACKLINK_FILTER, 3),
    );

    changeBacklinksFilter(filterOf("a"));
    await flush();
    await flush();

    expect(appState.lastError).toContain("disk full");
    // The stored filter comes back with the rows.
    expect(pageBacklinks).toHaveBeenCalledTimes(1);
    expect(ids()).toEqual(["stored"]);
    expect(backlinksFilter().clauses).toEqual([]);
    expect(backlinksTotal()).toBe(3);
  });

  it("a_reply_for_a_page_the_user_left_is_dropped", async () => {
    const running = deferred();
    vi.mocked(setBacklinksFilter).mockReturnValueOnce(running.promise);

    changeBacklinksFilter(filterOf("a"));
    setAppState("page", page("elsewhere"));
    resetBacklinksFilter();
    running.settle(reply(["from-the-old-page"], filterOf("a")));
    await flush();

    expect(ids()).toEqual([]);
    expect(backlinksFilter().clauses).toEqual([]);
  });

  it("sends_the_slug_and_the_filter", async () => {
    vi.mocked(setBacklinksFilter).mockResolvedValue(reply([], filterOf("a")));
    changeBacklinksFilter(filterOf("a"));
    await flush();
    expect(setBacklinksFilter).toHaveBeenCalledWith("project", EMPTY_BACKLINK_FILTER, filterOf("a"));
  });
});

describe("the base a set carries (RFC 0683 three-way merge)", () => {
  it("base_is_the_filter_on_screen_when_the_user_clicks", async () => {
    vi.mocked(setBacklinksFilter).mockResolvedValue(reply([], filterOf("a")));
    // The user clicks with `a` on screen: that is the base the backend
    // merges against, read before the optimistic write moves the signal.
    changeBacklinksFilter(filterOf("a"));
    await flush();
    changeBacklinksFilter(filterOf("a", "b"));
    await flush();
    expect(vi.mocked(setBacklinksFilter).mock.calls[0][1]).toEqual(EMPTY_BACKLINK_FILTER);
    expect(vi.mocked(setBacklinksFilter).mock.calls[1][1]).toEqual(filterOf("a"));
  });

  it("a_coalesced_ask_keeps_its_first_base", async () => {
    const first = deferred();
    vi.mocked(setBacklinksFilter)
      .mockReturnValueOnce(first.promise)
      .mockResolvedValue(reply([], filterOf("a", "b", "c")));

    changeBacklinksFilter(filterOf("a")); // on the wire, base empty
    changeBacklinksFilter(filterOf("a", "b")); // queued, base a
    changeBacklinksFilter(filterOf("a", "b", "c")); // overwrites, still base a
    first.settle(reply([], filterOf("a")));
    await flush();

    expect(setBacklinksFilter).toHaveBeenCalledTimes(2);
    const [, base, next] = vi.mocked(setBacklinksFilter).mock.calls[1];
    expect(base).toEqual(filterOf("a"));
    expect(next).toEqual(filterOf("a", "b", "c"));
  });
});

describe("the cursor after a filter", () => {
  it("a_filter_that_drops_the_cursor_row_lands_the_cursor", async () => {
    setAppState({
      backlinks: [row("a"), row("b")],
      selectedBacklinkBlockId: "b",
    });
    vi.mocked(setBacklinksFilter).mockResolvedValueOnce(
      reply(["a"], filterOf("x"), 2),
    );

    changeBacklinksFilter(filterOf("x"));
    await flush();

    // First remaining row.
    expect(appState.selectedBacklinkBlockId).toBe("a");
  });

  it("a_filter_matching_nothing_lands_the_cursor_on_the_last_outline_block", async () => {
    setOutline([
      { id: "o1", text: "one", children: [] },
      { id: "o2", text: "two", children: [] },
    ] as never);
    setAppState({
      backlinks: [row("a")],
      selectedBacklinkBlockId: "a",
    });
    vi.mocked(setBacklinksFilter).mockResolvedValueOnce(
      reply([], filterOf("x"), 1),
    );

    changeBacklinksFilter(filterOf("x"));
    await flush();

    expect(appState.selectedBacklinkBlockId).toBeNull();
    expect(appState.selectedBlockId).toBe("o2");
  });

  it("a_cursor_in_the_outline_is_left_alone", async () => {
    setAppState({ selectedBlockId: "o1", selectedBacklinkBlockId: null });
    vi.mocked(setBacklinksFilter).mockResolvedValueOnce(reply([], filterOf("x")));

    changeBacklinksFilter(filterOf("x"));
    await flush();

    expect(appState.selectedBlockId).toBe("o1");
  });
});

describe("a failed set does not eat the change queued behind it", () => {
  it("the_follow_up_is_rebased_onto_the_base_of_the_ask_that_failed", async () => {
    const first = deferred();
    vi.mocked(setBacklinksFilter)
      .mockReturnValueOnce(first.promise)
      .mockResolvedValue(reply(["rows"], filterOf("x", "y")));
    vi.mocked(pageBacklinks).mockResolvedValue(reply([], EMPTY_BACKLINK_FILTER));

    changeBacklinksFilter(filterOf("x"));
    // Queued while the first is on the wire: its base is the optimistic {x}.
    changeBacklinksFilter(filterOf("x", "y"));
    first.fail(new Error("lock busy"));
    await flush();
    await flush();

    const second = vi.mocked(setBacklinksFilter).mock.calls[1];
    // The backend never got x, so the merge must see x as part of this diff.
    expect(second[1]).toEqual(EMPTY_BACKLINK_FILTER);
    expect(second[2]).toEqual(filterOf("x", "y"));
  });
});

describe("a reply asked around a set is never the one that lands last by accident", () => {
  it("a_drain_asked_while_a_set_runs_cannot_bring_the_old_filter_back", async () => {
    const set = deferred();
    const drain = deferred();
    vi.mocked(setBacklinksFilter).mockReturnValueOnce(set.promise);
    vi.mocked(pageBacklinks)
      .mockReturnValueOnce(drain.promise)
      .mockResolvedValue(reply(["fresh"], filterOf("x")));

    changeBacklinksFilter(filterOf("x"));
    const done = trackBacklinks();
    // The set answers first, the drain (computed before the set wrote) after.
    set.settle(reply(["from-the-set"], filterOf("x")));
    await flush();
    drain.settle(reply(["old-rows"], EMPTY_BACKLINK_FILTER, 9));
    await done;
    await flush();

    expect(ids()).toEqual(["fresh"]);
    expect(backlinksFilter().clauses).toHaveLength(1);
    // Dropped, then asked again: nothing is left stale.
    expect(pageBacklinks).toHaveBeenCalledTimes(2);
  });

  it("a_set_on_the_page_left_does_not_swallow_the_new_pages_reply", async () => {
    const set = deferred();
    vi.mocked(setBacklinksFilter).mockReturnValueOnce(set.promise);
    vi.mocked(pageBacklinks).mockResolvedValue(reply(["b-row"], EMPTY_BACKLINK_FILTER));

    changeBacklinksFilter(filterOf("x"));
    // The navigation effect, as backlinks-effect.ts runs it.
    setAppState({ page: page("small"), ...emptyBacklinks() });
    resetBacklinksFilter();
    await trackBacklinks();
    expect(ids()).toEqual(["b-row"]);

    set.settle(reply(["a-row"], filterOf("x")));
    await flush();
    await flush();
    expect(ids()).toEqual(["b-row"]);
  });

  it("a_same_page_reply_dropped_for_a_set_is_asked_again_when_the_set_ends", async () => {
    const set = deferred();
    vi.mocked(setBacklinksFilter).mockReturnValueOnce(set.promise);
    vi.mocked(pageBacklinks).mockResolvedValue(reply(["after"], filterOf("x")));

    changeBacklinksFilter(filterOf("x"));
    await trackBacklinks();
    expect(ids()).toEqual([]);

    set.settle(reply(["set"], filterOf("x")));
    await flush();
    await flush();
    expect(pageBacklinks).toHaveBeenCalledTimes(2);
    expect(ids()).toEqual(["after"]);
  });

  it("an_order_reply_asked_during_a_set_cannot_revert_the_filter", async () => {
    const set = deferred();
    const order = deferred();
    vi.mocked(setBacklinksFilter).mockReturnValueOnce(set.promise);
    vi.mocked(setBacklinksOrder).mockReturnValueOnce(order.promise);
    vi.mocked(pageBacklinks).mockResolvedValue(
      { ...reply(["fresh"], filterOf("x")), backlinks_order: "oldest" } as PageBacklinks,
    );

    changeBacklinksFilter(filterOf("x"));
    const toggled = toggleBacklinksOrder();
    set.settle(reply(["set"], filterOf("x")));
    await flush();
    order.settle({ ...reply(["unfiltered"], EMPTY_BACKLINK_FILTER), backlinks_order: "oldest" } as PageBacklinks);
    await toggled;
    await flush();

    expect(backlinksFilter().clauses).toHaveLength(1);
    expect(ids()).toEqual(["fresh"]);
    expect(appState.backlinksOrder).toBe("oldest");
  });

  it("a_set_reply_computed_before_the_order_toggle_cannot_revert_it", async () => {
    const set = deferred();
    vi.mocked(setBacklinksFilter).mockReturnValueOnce(set.promise);
    vi.mocked(setBacklinksOrder).mockResolvedValueOnce(
      { ...reply(["o"], EMPTY_BACKLINK_FILTER), backlinks_order: "oldest" } as PageBacklinks,
    );
    vi.mocked(pageBacklinks).mockResolvedValue(
      { ...reply(["fresh"], filterOf("x")), backlinks_order: "oldest" } as PageBacklinks,
    );
    setAppState("backlinksOrder", "newest");

    changeBacklinksFilter(filterOf("x"));
    await toggleBacklinksOrder();
    expect(appState.backlinksOrder).toBe("oldest");
    set.settle(reply(["old-order"], filterOf("x")));
    await flush();
    await flush();

    expect(appState.backlinksOrder).toBe("oldest");
    expect(ids()).toEqual(["fresh"]);
  });
});

describe("a reply that says the same thing keeps the chips it already drew", () => {
  it("equal_clauses_in_a_reply_keep_their_identity", async () => {
    vi.mocked(setBacklinksFilter).mockResolvedValue(reply([], filterOf("a", "b")));
    changeBacklinksFilter(filterOf("a", "b"));
    const before = backlinksFilter().clauses.slice();
    await flush();
    const after = backlinksFilter().clauses;
    expect(after).toHaveLength(2);
    expect(after[0]).toBe(before[0]);
    expect(after[1]).toBe(before[1]);
  });

  it("a_clause_the_reply_relabels_is_taken_from_the_reply", async () => {
    const withLabel = (label: string): BacklinkFilter => ({
      clauses: [{ facet: { kind: "page", slug: "p", label, page_id: "id" } as never, exclude: false }],
    });
    vi.mocked(setBacklinksFilter).mockResolvedValue(reply([], withLabel("New")));
    changeBacklinksFilter(withLabel("Old"));
    await flush();
    expect(JSON.stringify(backlinksFilter())).toContain("New");
  });
});

describe("the cursor is only moved when it was in the section", () => {
  it("a_stale_backlink_cursor_behind_an_outline_cursor_is_not_ours_to_move", async () => {
    setOutline([
      { id: "o1", text: "one", children: [] },
      { id: "o2", text: "two", children: [] },
    ] as never);
    setAppState({ selectedBlockId: "o1", selectedBacklinkBlockId: "gone" });
    vi.mocked(setBacklinksFilter).mockResolvedValueOnce(reply([], filterOf("x")));

    changeBacklinksFilter(filterOf("x"));
    await flush();

    expect(appState.selectedBlockId).toBe("o1");
  });
});
