/**
 * Arriving at and leaving the journal stream: a new journal day re-anchors
 * it, and back / forward reopen the anchor and give focus back to the day
 * that had it.
 */
import { createRoot } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, PageKind, PageMeta, PageView } from "@outl/shared/api/types";
import type { StreamDayReply } from "@outl/shared/api/journal-stream";
import type { NavRecorder } from "@outl/shared/navigation";

const api = vi.hoisted(() => ({
  journalSpine: vi.fn(),
  journalStreamDays: vi.fn(),
  openExistingPage: vi.fn(),
  openJournalFor: vi.fn(),
  openPageBySlug: vi.fn(),
  resolveRef: vi.fn(),
  editBlock: vi.fn(),
  toggleTodo: vi.fn(),
  runAutoRunBlocks: vi.fn(),
}));

vi.mock("@outl/shared/api/journal-stream", () => ({
  journalSpine: api.journalSpine,
  journalStreamDays: api.journalStreamDays,
}));
vi.mock("@outl/shared/api/graph", () => ({ openExistingPage: api.openExistingPage }));
vi.mock("@outl/shared/api/commands", () => ({
  editBlock: api.editBlock,
  toggleTodo: api.toggleTodo,
  runAutoRunBlocks: api.runAutoRunBlocks,
  openJournalFor: api.openJournalFor,
  openPageBySlug: api.openPageBySlug,
  resolveRef: api.resolveRef,
  listTemplates: vi.fn(async () => []),
  runCodeBlock: vi.fn(),
  setBlockProperty: vi.fn(),
  resolveEmbeds: vi.fn(async () => ({})),
  resolvePageEmbeds: vi.fn(async () => ({})),
}));
vi.mock("@outl/shared/boot", () => ({ whenFirstContent: () => Promise.resolve() }));
vi.mock("@outl/shared/plugins/transformer-registry", () => ({
  runTransform: vi.fn(),
  transformerFor: vi.fn(() => null),
}));

import { anchorSlug, focusedSlug, resetStreamSlice } from "../lib/journal-stream-store";
import { createDesktopNav, setNavRecorder } from "../lib/nav-history";
import { setStreamFocusHooks, activate } from "../lib/stream-focus";
import { resetStreamResume } from "../lib/stream-nav";
import { appState, setAppState, setOutline } from "../lib/store";
import { JournalStream } from "./JournalStream";

const TODAY = "2026-12-06";
const D1 = "2026-12-05";
const D2 = "2026-12-03";
const flush = async () => {
  for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
};

const block = (id: string): BlockNode =>
  ({ id, text: id, todo: null, tokens: [{ kind: "plain", value: id }], collapsed: false, properties: [], children: [] }) as BlockNode;

const meta = (slug: string, kind: PageKind): PageMeta => ({ id: `id-${slug}`, slug, title: slug, kind }) as PageMeta;

function view(slug: string, kind: PageKind = "journal"): PageView {
  return {
    page: meta(slug, kind),
    outline: [block(`${slug}-a`)],
    backlinks: [],
    backlinks_order: "newest",
    page_properties: [],
    warnings: [],
  } as unknown as PageView;
}

const reply = (slug: string): StreamDayReply => ({ slug, view: view(slug), hidden_rows: 0 });

class FakeObserver {
  static all: FakeObserver[] = [];
  observed = new Set<Element>();
  constructor(
    public cb: IntersectionObserverCallback,
    public opts?: IntersectionObserverInit,
  ) {
    FakeObserver.all.push(this);
  }
  observe(el: Element) {
    this.observed.add(el);
  }
  unobserve(el: Element) {
    this.observed.delete(el);
  }
  disconnect() {
    this.observed.clear();
  }
  fire(targets: Element[]) {
    this.cb(
      targets.map((target) => ({ target, isIntersecting: true }) as IntersectionObserverEntry),
      this as unknown as IntersectionObserver,
    );
  }
}
const sentinelObserver = () =>
  [...FakeObserver.all].reverse().find((o) => o.opts?.rootMargin === "0px 0px 150% 0px");

let dispose: (() => void) | undefined;
let disposeNav: (() => void) | undefined;
let nav: NavRecorder;
let scroller: HTMLDivElement;

function mountStream() {
  scroller = document.createElement("div");
  document.body.append(scroller);
  dispose = render(
    () => <JournalStream scroller={() => scroller} live={() => <div data-live-body>live</div>} header={() => <h1 />} />,
    scroller,
  );
}
function unmountStream() {
  dispose?.();
  dispose = undefined;
  scroller?.remove();
}

/** What `applyView` does to the page, plus what `<OutlineView />` does about the surface. */
function applyView(v: PageView) {
  setAppState("page", v.page);
  setOutline(v.outline);
  if (v.page.kind === "journal" && !dispose) mountStream();
  if (v.page.kind !== "journal") unmountStream();
}

async function loadFirstBatch() {
  await flush();
  sentinelObserver()!.fire([...sentinelObserver()!.observed]);
  await flush();
}

beforeEach(() => {
  FakeObserver.all = [];
  vi.stubGlobal("IntersectionObserver", FakeObserver);
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => setTimeout(() => cb(0), 0) as unknown as number);
  vi.stubGlobal("cancelAnimationFrame", (id: number) => clearTimeout(id));
  for (const f of Object.values(api)) f.mockReset();
  api.journalSpine.mockResolvedValue([D1, D2]);
  api.journalStreamDays.mockImplementation(async (slugs: string[]) => slugs.map(reply));
  api.openExistingPage.mockImplementation(async (slug: string) => view(slug));
  api.openJournalFor.mockImplementation(async (slug: string) => view(slug));
  api.openPageBySlug.mockImplementation(async (slug: string) => view(slug, "page"));
  api.resolveRef.mockImplementation(async (slug: string) => meta(slug, "page"));
  api.runAutoRunBlocks.mockResolvedValue({ ran: 0, view: view(TODAY) });
  resetStreamSlice();
  resetStreamResume();
  setStreamFocusHooks({});
  setAppState("focusBlockId", null);
  setAppState("editingBlockId", null);
  setAppState("page", meta(TODAY, "journal"));
  setOutline([block("t1")]);
  setAppState("selectedBlockId", "t1");
  disposeNav = createRoot((d) => {
    nav = createDesktopNav(applyView);
    setNavRecorder(nav);
    return d;
  });
});

afterEach(() => {
  unmountStream();
  disposeNav?.();
  setNavRecorder(null);
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

describe("re-anchoring", () => {
  it("quick_switcher_to_journal_reanchors_and_refetches_spine", async () => {
    api.journalSpine.mockImplementation(async (before: string) => (before === TODAY ? [D1, D2] : ["2026-12-01"]));
    mountStream();
    await loadFirstBatch();
    expect(api.journalSpine).toHaveBeenCalledTimes(1);

    // Cmd+P to an older day: `navigateTo` applies its view.
    applyView(view(D2));
    await flush();

    expect(anchorSlug()).toBe(D2);
    expect(focusedSlug()).toBe(D2);
    expect(api.journalSpine).toHaveBeenCalledTimes(2);
    expect(api.journalSpine).toHaveBeenLastCalledWith(D2);
    // The window started over: the old days are gone, the new spine is shown.
    const sections = [...document.querySelectorAll("[data-stream-section]")].map(
      (e) => (e as HTMLElement).dataset.streamSection,
    );
    expect(sections).toEqual([D2, "2026-12-01"]);
  });
});

describe("history", () => {
  it("moving focus between days records no history entry", async () => {
    await flush();
    mountStream();
    await loadFirstBatch();
    expect(activate(D1, `${D1}-a`, "focus")).toBe(true);
    await flush();
    expect(appState.page?.slug).toBe(D1);
    expect(nav.canBack()).toBe(false);
  });

  it("back_after_focus_move_restores_stream_anchor", async () => {
    await flush();
    mountStream();
    await loadFirstBatch();
    activate(D1, `${D1}-a`, "focus");
    await flush();

    // Leave for a page, as `[[X]]` does.
    applyView(view("tag", "page"));
    await flush();
    expect(nav.canBack()).toBe(true);

    await nav.back();
    await loadFirstBatch();
    await flush();

    // The anchor is what reopened, not the day that had focus...
    expect(api.openJournalFor).toHaveBeenCalledWith(TODAY);
    expect(api.openJournalFor).not.toHaveBeenCalledWith(D1);
    expect(anchorSlug()).toBe(TODAY);
    // ...and focus went back to that day.
    expect(focusedSlug()).toBe(D1);
    expect(appState.page?.slug).toBe(D1);
  });

  it("a fresh arrival at the same anchor does not resume an old focus", async () => {
    await flush();
    mountStream();
    await loadFirstBatch();
    activate(D1, `${D1}-a`, "focus");
    await flush();
    applyView(view("tag", "page"));
    await flush();

    // Not history: the user asked for today again.
    applyView(view(TODAY));
    await loadFirstBatch();
    expect(focusedSlug()).toBe(TODAY);
  });
});
