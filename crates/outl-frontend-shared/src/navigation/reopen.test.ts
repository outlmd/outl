import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../api/commands", () => ({
  openJournalFor: vi.fn(async (slug: string) => ({ page: { slug, kind: "journal" } })),
  openPageBySlug: vi.fn(async (slug: string) => ({ page: { slug, kind: "page" } })),
  resolveRef: vi.fn(),
}));

import { openJournalFor, openPageBySlug, resolveRef } from "../api/commands";
import type { PageMeta } from "../api/types";
import type { NavLocation } from "./nav-recorder";
import { createLocationOpener } from "./reopen";

const loc = (kind: NavLocation["kind"], slug: string, focusBlockId: string | null = null) => ({
  kind,
  slug,
  focusBlockId,
});

describe("createLocationOpener", () => {
  const apply = vi.fn();
  const setFocus = vi.fn();
  const open = createLocationOpener({ apply, setFocus });

  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(resolveRef).mockImplementation(async (s) => ({ slug: s }) as PageMeta);
  });

  it("only re-zooms on the same page, with no IPC", async () => {
    expect(await open(loc("page", "a", "b1"), loc("page", "a"))).toBe(true);
    expect(setFocus).toHaveBeenCalledWith("b1");
    expect(apply).not.toHaveBeenCalled();
    expect(resolveRef).not.toHaveBeenCalled();
  });

  it("opens another page, then restores its zoom after the apply", async () => {
    expect(await open(loc("page", "tag", "z"), loc("journal", "2026-11-30"))).toBe(true);
    expect(openPageBySlug).toHaveBeenCalledWith("tag");
    expect(apply.mock.invocationCallOrder[0]).toBeLessThan(setFocus.mock.invocationCallOrder[0]);
  });

  it("reopens a journal day without asking whether it exists", async () => {
    expect(await open(loc("journal", "2026-11-29"), loc("page", "a"))).toBe(true);
    expect(resolveRef).not.toHaveBeenCalled();
    expect(openJournalFor).toHaveBeenCalledWith("2026-11-29");
  });

  it("refuses a deleted page and never opens (so never creates) it", async () => {
    vi.mocked(resolveRef).mockResolvedValue(null);
    expect(await open(loc("page", "gone"), null)).toBe(false);
    expect(openPageBySlug).not.toHaveBeenCalled();
  });

  // resolveRef's last rung is a title match: a deleted `meeting` must not
  // reopen the page titled "Meeting" that lives at another slug.
  it("refuses when the resolver lands on a different page", async () => {
    vi.mocked(resolveRef).mockResolvedValue({ slug: "meeting-notes" } as PageMeta);
    expect(await open(loc("page", "meeting"), null)).toBe(false);
    expect(openPageBySlug).not.toHaveBeenCalled();
  });
});
