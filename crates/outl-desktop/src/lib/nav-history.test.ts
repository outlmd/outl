/**
 * Back / forward on the desktop: the recorder watching `appState`, and
 * the `open` that restores an entry. Rules the scenario pins:
 * intermediate states of one navigation collapse, a reload that keeps
 * the location records nothing, and back never creates a page.
 */
import { createRoot } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PageKind, PageMeta, PageView } from "@outl/shared/api/types";
import type { NavRecorder } from "@outl/shared/navigation";

vi.mock("@outl/shared/api/commands", () => ({
  nextDay: vi.fn(async () => "2026-01-02"),
  openJournalFor: vi.fn(),
  openPageBySlug: vi.fn(),
  previousDay: vi.fn(async () => "2025-12-31"),
  resolveRef: vi.fn(),
  todaySlug: vi.fn(async () => "2026-01-01"),
}));

import { openJournalFor, openPageBySlug, resolveRef } from "@outl/shared/api/commands";

import { createDesktopNav, installMouseNav } from "./nav-history";
import { createHandlerCtx } from "./handler-context";
import { cursorHandlers } from "./cursor-handlers";
import { appState, setAppState } from "./store";

function meta(slug: string, kind: PageKind): PageMeta {
  return { id: `id-${slug}`, slug, title: slug, kind } as PageMeta;
}

function view(slug: string, kind: PageKind): PageView {
  return { page: meta(slug, kind), outline: [], backlinks: [] } as unknown as PageView;
}

const flush = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
};

/** What `applyView` does to the store, minus everything unrelated. */
const applyView = (v: PageView) => setAppState("page", v.page);

function setup() {
  let nav!: NavRecorder;
  const dispose = createRoot((d) => {
    nav = createDesktopNav(applyView);
    return d;
  });
  return { nav, dispose };
}

/** A user-asked navigation, as `navigateTo` does it. */
function go(slug: string, kind: PageKind) {
  setAppState("focusBlockId", null);
  setAppState("page", meta(slug, kind));
}

describe("desktop navigation history", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setAppState("page", meta("2026-01-01", "journal"));
    setAppState("focusBlockId", null);
    const known = new Set(["2026-01-01", "tag"]);
    vi.mocked(resolveRef).mockImplementation(async (s) =>
      known.has(s) ? meta(s, "page") : null,
    );
    vi.mocked(openJournalFor).mockImplementation(async (s) => view(s, "journal"));
    vi.mocked(openPageBySlug).mockImplementation(async (s) => view(s, "page"));
  });

  it("walks today -> zoom -> tag back and forth", async () => {
    const { nav, dispose } = setup();
    await flush();

    setAppState("focusBlockId", "b1");
    await flush();
    go("tag", "page");
    await flush();
    expect(nav.canBack()).toBe(true);

    await nav.back();
    expect(appState.page?.slug).toBe("2026-01-01");
    expect(appState.focusBlockId).toBe("b1");

    await nav.back();
    expect(appState.page?.slug).toBe("2026-01-01");
    expect(appState.focusBlockId).toBeNull();

    await nav.forward();
    expect(appState.focusBlockId).toBe("b1");
    await nav.forward();
    expect(appState.page?.slug).toBe("tag");
    expect(nav.canForward()).toBe(false);
    dispose();
  });

  it("does not record a reload that keeps the location", async () => {
    const { nav, dispose } = setup();
    await flush();
    setAppState("page", meta("2026-01-01", "journal"));
    await flush();
    expect(nav.canBack()).toBe(false);
    dispose();
  });

  it("skips a page that no longer exists and never opens it", async () => {
    const { nav, dispose } = setup();
    await flush();
    go("gone", "page");
    await flush();
    go("tag", "page");
    await flush();

    await nav.back();
    expect(openPageBySlug).not.toHaveBeenCalledWith("gone");
    expect(appState.page?.slug).toBe("2026-01-01");
    dispose();
  });

  it("NavigateBack / NavigateForward handlers drive the recorder", async () => {
    const { nav, dispose } = setup();
    await flush();
    go("tag", "page");
    await flush();
    const h = cursorHandlers(
      createHandlerCtx({ applyView, setError: vi.fn(), nav }),
    );
    // From a page: history.
    await h.NavigateBack?.();
    expect(appState.page?.slug).toBe("2026-01-01");
    await flush();
    // On a journal with no zoom: days, not forward to the page.
    await h.NavigateForward?.();
    expect(appState.page?.slug).toBe("2026-01-02");
    await flush();
    await h.NavigateBack?.();
    expect(appState.page?.slug).toBe("2025-12-31");
    dispose();
  });

  it("a zoom inside a journal walks history, not days", async () => {
    const { nav, dispose } = setup();
    await flush();
    setAppState("focusBlockId", "b1");
    await flush();
    const h = cursorHandlers(
      createHandlerCtx({ applyView, setError: vi.fn(), nav }),
    );
    await h.NavigateBack?.();
    expect(appState.page?.slug).toBe("2026-01-01");
    expect(appState.focusBlockId).toBeNull();
    expect(openJournalFor).not.toHaveBeenCalled();
    dispose();
  });
});

describe("mouse back / forward buttons", () => {
  it("button 3 goes back, 4 goes forward, others are ignored", () => {
    const nav = { back: vi.fn(async () => true), forward: vi.fn(async () => true) };
    const off = installMouseNav(() => nav as unknown as NavRecorder);
    const fire = (button: number) => {
      const e = new MouseEvent("mouseup", { button, cancelable: true });
      window.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(fire(3)).toBe(true);
    expect(nav.back).toHaveBeenCalledTimes(1);
    expect(fire(4)).toBe(true);
    expect(nav.forward).toHaveBeenCalledTimes(1);
    expect(fire(0)).toBe(false);
    off();
    fire(3);
    expect(nav.back).toHaveBeenCalledTimes(1);
  });
});
