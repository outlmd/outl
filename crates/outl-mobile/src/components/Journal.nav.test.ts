/**
 * The recorder as the phone wires it: location from view + zoom, reopen
 * through the navigation opener, and back never creating a page.
 */
import { createRoot, createSignal } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageView } from "@outl/shared/api/types";

const api = vi.hoisted(() => ({
  openJournalFor: vi.fn(),
  openPageBySlug: vi.fn(),
  resolveRef: vi.fn(),
}));
vi.mock("@outl/shared/api/commands", () => api);

import { createJournalNav } from "./Journal.nav";

const flush = () => new Promise<void>((r) => setTimeout(r, 0));
const mk = (slug: string, kind: "journal" | "page"): PageView =>
  ({ page: { id: slug, slug, title: slug, kind }, outline: [] }) as unknown as PageView;

function setup() {
  const [view, setView] = createSignal<PageView | null>(null);
  const [focus, setFocus] = createSignal<string | null>(null);
  const openView = vi.fn((v: PageView) => {
    setFocus(null);
    setView(v);
  });
  const nav = createRoot(() =>
    createJournalNav({ view, focusBlockId: focus, openView, setFocusBlockId: setFocus }),
  );
  return { nav, view, setView, focus, setFocus, openView };
}

beforeEach(() => {
  api.openJournalFor.mockReset().mockImplementation(async (s: string) => mk(s, "journal"));
  api.openPageBySlug.mockReset().mockImplementation(async (s: string) => mk(s, "page"));
  api.resolveRef.mockReset().mockImplementation(async (s: string) => ({ slug: s }));
});

describe("createJournalNav", () => {
  it("today -> zoom -> tag -> back -> back -> forward", async () => {
    const t = setup();
    t.setView(mk("2026-11-30", "journal"));
    await flush();
    t.setFocus("b1");
    await flush();
    t.openView(mk("tag", "page"));
    await flush();
    expect(t.nav.canBack()).toBe(true);

    await t.nav.back(); // zoom on today
    expect(t.view()?.page.slug).toBe("2026-11-30");
    expect(t.focus()).toBe("b1");

    await t.nav.back(); // today, no zoom
    expect(t.view()?.page.slug).toBe("2026-11-30");
    expect(t.focus()).toBeNull();
    expect(t.nav.canBack()).toBe(false);

    await t.nav.forward(); // zoom only: same page, no reopen
    expect(t.focus()).toBe("b1");
    // Only the first back crossed pages; the rest were zoom-only.
    expect(api.openJournalFor).toHaveBeenCalledTimes(1);
    expect(t.nav.canForward()).toBe(true);
  });

  it("never opens (so never creates) a page that no longer exists", async () => {
    const t = setup();
    t.setView(mk("gone", "page"));
    await flush();
    t.openView(mk("2026-11-30", "journal"));
    await flush();
    api.resolveRef.mockResolvedValue(null);

    expect(await t.nav.back()).toBe(false);
    expect(api.openPageBySlug).not.toHaveBeenCalled();
    expect(t.view()?.page.slug).toBe("2026-11-30");
  });
});
