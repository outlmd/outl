/**
 * A mutation reply is about the page it was asked of. In the journal stream
 * the user can be on another day by the time it lands, and applying it would
 * put the old day back and re-anchor the stream on it.
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageView } from "@outl/shared/api/types";

import { createHandlerCtx } from "./handler-context";
import { appState, setAppState } from "./store";

vi.mock("./outline-navigation", () => ({ applyView: vi.fn() }));

const view = (id: string) => ({ page: { id }, outline: [] }) as unknown as PageView;

beforeEach(() => {
  setAppState("page", { id: "today", slug: "today", title: "t", kind: "journal" } as never);
  setAppState("selectedBlockId", "keep");
});

describe("runOn / runEach with a stale reply", () => {
  it("drops_the_reply_and_the_selection_write_for_a_day_that_is_no_longer_open", async () => {
    const applyView = vi.fn();
    const ctx = createHandlerCtx({ applyView, setError: vi.fn() });
    let land!: (v: PageView) => void;
    const pending = ctx.runOn(new Promise<PageView>((r) => (land = r)), "from-old-day");
    setAppState("page", { id: "yesterday", slug: "y", title: "y", kind: "journal" } as never);
    land(view("today"));
    await pending;
    expect(applyView).not.toHaveBeenCalled();
    expect(appState.selectedBlockId).toBe("keep");
    expect(appState.page?.id).toBe("yesterday");
  });

  it("applies_a_reply_for_the_open_page", async () => {
    const applyView = vi.fn();
    const ctx = createHandlerCtx({ applyView, setError: vi.fn() });
    await ctx.runOn(Promise.resolve(view("today")), "next");
    expect(applyView).toHaveBeenCalledTimes(1);
    expect(appState.selectedBlockId).toBe("next");
    await ctx.runEach(["a", "b"], async () => view("today"));
    expect(applyView).toHaveBeenCalledTimes(2);
  });

  it("navigateTo_still_shows_a_page_that_is_not_the_open_one", async () => {
    const applyView = vi.fn();
    const ctx = createHandlerCtx({ applyView, setError: vi.fn() });
    await ctx.navigateTo(Promise.resolve(view("elsewhere")));
    expect(applyView).toHaveBeenCalledTimes(1);
  });
});
