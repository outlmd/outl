import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const persist = vi.fn();
vi.mock("../api/commands", () => ({
  persistSectionFold: (...args: unknown[]) => persist(...args),
}));

import type { SectionFolds } from "../api/types";
import {
  SECTION_FOLD_DEFAULTS,
  configureSectionFold,
  foldReadTicket,
  hydrateSectionFolds,
  resetSectionFolds,
  sectionFolded,
  setSectionFolded,
  toggleSectionFolded,
} from "./pref";

const stored = (over: Partial<SectionFolds> = {}): SectionFolds => ({
  backlinks: false,
  nested_pages: false,
  namespace_mentions: true,
  ...over,
});

const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  persist.mockReset();
  persist.mockImplementation(async () => stored());
  resetSectionFolds();
});
afterEach(() => {
  configureSectionFold({ onError: () => {} });
  vi.restoreAllMocks();
});

describe("section fold preference", () => {
  it("starts_at_the_defaults", () => {
    expect(sectionFolded("backlinks")).toBe(SECTION_FOLD_DEFAULTS.backlinks);
    expect(sectionFolded("nested-pages")).toBe(false);
    expect(sectionFolded("namespace-mentions")).toBe(true);
  });

  it("toggle_flips_immediately_and_persists_once", async () => {
    expect(toggleSectionFolded("nested-pages")).toBe(true);
    expect(sectionFolded("nested-pages")).toBe(true);
    expect(persist).toHaveBeenCalledTimes(1);
    expect(persist).toHaveBeenCalledWith("nested-pages", true);
  });

  it("the_write_reply_hydrates_every_section", async () => {
    persist.mockImplementation(async () => stored({ backlinks: true, namespace_mentions: false }));
    setSectionFolded("nested-pages", true);
    await flush();
    expect(sectionFolded("backlinks")).toBe(true);
    expect(sectionFolded("namespace-mentions")).toBe(false);
    // The reply did not carry the toggled section as folded: the stored value wins.
    expect(sectionFolded("nested-pages")).toBe(false);
  });

  it("hydrate_with_null_or_undefined_changes_nothing", () => {
    const t = foldReadTicket();
    hydrateSectionFolds(null, t);
    hydrateSectionFolds(undefined, t);
    expect(sectionFolded("namespace-mentions")).toBe(true);
  });

  it("hydrate_applies_a_reply_when_no_write_intervened", () => {
    const t = foldReadTicket();
    hydrateSectionFolds(stored({ backlinks: true }), t);
    expect(sectionFolded("backlinks")).toBe(true);
  });

  it("a_reply_asked_before_a_fold_write_never_flips_it_back", async () => {
    const t = foldReadTicket();
    persist.mockImplementation(async () => stored({ backlinks: true }));
    setSectionFolded("backlinks", true);
    hydrateSectionFolds(stored({ backlinks: false }), t);
    expect(sectionFolded("backlinks")).toBe(true);
    await flush();
    hydrateSectionFolds(stored({ backlinks: false }), t);
    expect(sectionFolded("backlinks")).toBe(true);
  });

  it("a_ticket_taken_while_a_write_is_pending_is_stale_after_it_settles", async () => {
    let release!: (v: SectionFolds) => void;
    persist.mockImplementation(() => new Promise<SectionFolds>((r) => (release = r)));
    setSectionFolded("backlinks", true);
    const t = foldReadTicket();
    release(stored({ backlinks: true }));
    await flush();
    hydrateSectionFolds(stored({ backlinks: false }), t);
    expect(sectionFolded("backlinks")).toBe(true);
  });

  it("a_burst_of_clicks_lands_on_the_last_one", async () => {
    const releases: Array<(v: SectionFolds) => void> = [];
    persist.mockImplementation(() => new Promise<SectionFolds>((r) => releases.push(r)));
    setSectionFolded("backlinks", true);
    setSectionFolded("backlinks", false);
    releases[0](stored({ backlinks: true }));
    await flush();
    expect(sectionFolded("backlinks")).toBe(false);
    releases[1](stored({ backlinks: false }));
    await flush();
    expect(sectionFolded("backlinks")).toBe(false);
  });

  it("a_rejected_write_reverts_and_reports", async () => {
    const onError = vi.fn();
    configureSectionFold({ onError });
    persist.mockImplementation(async () => {
      throw new Error("disk full");
    });
    setSectionFolded("nested-pages", true);
    expect(sectionFolded("nested-pages")).toBe(true);
    await flush();
    expect(sectionFolded("nested-pages")).toBe(false);
    expect(onError).toHaveBeenCalledWith("disk full");
  });

  it("nothing_touches_local_storage", async () => {
    const get = vi.spyOn(Storage.prototype, "getItem");
    const set = vi.spyOn(Storage.prototype, "setItem");
    toggleSectionFolded("backlinks");
    await flush();
    expect(get).not.toHaveBeenCalled();
    expect(set).not.toHaveBeenCalled();
  });
});
