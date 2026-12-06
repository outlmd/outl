/**
 * The journal stream component: older days appear below the anchor as the
 * reader nears the end, only one day is editable, and nothing loads before
 * the first frame. The editable body is a stub here (`live`); the real one
 * is covered by `LiveDayBody` and the stream-focus tests.
 */
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, PageMeta, PageView } from "@outl/shared/api/types";
import type { StreamDayReply } from "@outl/shared/api/journal-stream";

const api = vi.hoisted(() => ({
  journalSpine: vi.fn(),
  journalStreamDays: vi.fn(),
  openExistingPage: vi.fn(),
  editBlock: vi.fn(),
  toggleTodo: vi.fn(),
  runAutoRunBlocks: vi.fn(),
}));
const boot = vi.hoisted(() => ({ release: () => {}, gate: null as Promise<void> | null }));

vi.mock("@outl/shared/api/journal-stream", () => ({
  journalSpine: api.journalSpine,
  journalStreamDays: api.journalStreamDays,
}));
vi.mock("@outl/shared/api/graph", () => ({ openExistingPage: api.openExistingPage }));
vi.mock("@outl/shared/api/commands", () => ({
  editBlock: api.editBlock,
  toggleTodo: api.toggleTodo,
  runAutoRunBlocks: api.runAutoRunBlocks,
  listTemplates: vi.fn(async () => []),
  runCodeBlock: vi.fn(),
  setBlockProperty: vi.fn(),
  resolveEmbeds: vi.fn(async () => ({})),
  resolvePageEmbeds: vi.fn(async () => ({})),
}));
vi.mock("@outl/shared/boot", () => ({
  whenFirstContent: () => boot.gate,
}));
vi.mock("@outl/shared/plugins/transformer-registry", () => ({
  runTransform: vi.fn(),
  transformerFor: vi.fn(() => null),
}));

import { focusedSlug, resetStreamSlice } from "../lib/journal-stream-store";
import { setStreamFocusHooks } from "../lib/stream-focus";
import { appState, setAppState, setOutline } from "../lib/store";
import { JournalStream } from "./JournalStream";

const TODAY = "2026-12-06";
const D1 = "2026-12-05";
const D2 = "2026-12-03";
const flush = () => new Promise((r) => setTimeout(r, 0));

function block(id: string, text = id): BlockNode {
  return { id, text, todo: null, tokens: [{ kind: "plain", value: text }], collapsed: false, properties: [], children: [] } as BlockNode;
}

function view(slug: string, ids: string[]): PageView {
  return {
    page: { id: `id-${slug}`, slug, title: slug, kind: "journal" } as PageMeta,
    outline: ids.map((i) => block(i)),
    backlinks: [],
    backlinks_order: "newest",
    page_properties: [],
    warnings: [],
  } as unknown as PageView;
}

const reply = (slug: string, hidden = 0): StreamDayReply => ({
  slug,
  view: view(slug, [`${slug}-a`]),
  hidden_rows: hidden,
});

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
  fire(targets: Element[], isIntersecting = true) {
    this.cb(
      targets.map((target) => ({ target, isIntersecting }) as IntersectionObserverEntry),
      this as unknown as IntersectionObserver,
    );
  }
}

const sentinelObserver = () => FakeObserver.all.find((o) => o.opts?.rootMargin === "0px 0px 150% 0px");
const headingObserver = () => FakeObserver.all.find((o) => o.opts?.rootMargin === "0px 0px -70% 0px");

let dispose: (() => void) | undefined;
let scroller: HTMLDivElement;

function mount() {
  scroller = document.createElement("div");
  document.body.append(scroller);
  dispose = render(
    () => (
      <JournalStream
        scroller={() => scroller}
        live={() => <div data-live-body>live</div>}
        header={(d) => <h1 data-stub-header data-readonly={String(d.readOnly)} data-placement={d.placement} data-page={d.page?.slug} />}
      />
    ),
    scroller,
  );
}

const sections = () => [...document.querySelectorAll("[data-stream-section]")].map((e) => (e as HTMLElement).dataset.streamSection);

beforeEach(() => {
  FakeObserver.all = [];
  vi.stubGlobal("IntersectionObserver", FakeObserver);
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => setTimeout(() => cb(0), 0) as unknown as number);
  vi.stubGlobal("cancelAnimationFrame", (id: number) => clearTimeout(id));
  for (const f of Object.values(api)) f.mockReset();
  api.journalSpine.mockResolvedValue([D1, D2]);
  api.journalStreamDays.mockImplementation(async (slugs: string[]) => slugs.map((s) => reply(s)));
  api.openExistingPage.mockImplementation(async (slug: string) => view(slug, [`${slug}-a`]));
  api.runAutoRunBlocks.mockResolvedValue({ ran: 0, view: view(TODAY, []) });
  boot.gate = Promise.resolve();
  resetStreamSlice();
  setStreamFocusHooks({});
  setAppState("page", view(TODAY, []).page);
  setOutline([block("t1")]);
  setAppState("selectedBlockId", "t1");
  setAppState("editingBlockId", null);
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function loadFirstBatch() {
  await flush();
  sentinelObserver()!.fire([...sentinelObserver()!.observed]);
  await flush();
  await flush();
}

describe("JournalStream", () => {
  it("each_day_carries_its_own_page_header_and_only_the_focused_one_is_live", async () => {
    mount();
    await loadFirstBatch();
    const headers = [...document.querySelectorAll<HTMLElement>("[data-stub-header]")];
    expect(headers.map((h) => [h.dataset.readonly, h.dataset.placement, h.dataset.page ?? null])).toEqual([
      ["false", "first", null],
      ["true", "next", D1],
      ["true", "next", D2],
    ]);
    // The header sits inside the day it names, so it scrolls with it.
    expect(document.querySelector(`[data-stream-section="${D1}"] [data-stream-day="${D1}"] h1`)).not.toBeNull();
  });

  it("the_scroller_reserves_room_for_the_pinned_day_header", async () => {
    mount();
    await loadFirstBatch();
    expect(scroller.classList.contains("outl-stream-scroller")).toBe(true);
    expect(scroller.style.getPropertyValue("--outl-stream-pin")).toMatch(/^\d+px$/);
    dispose?.();
    dispose = undefined;
    expect(scroller.classList.contains("outl-stream-scroller")).toBe(false);
  });

  it("loading_waits_for_first_content", async () => {
    let release: () => void = () => {};
    boot.gate = new Promise<void>((r) => (release = r));
    mount();
    await flush();
    expect(sentinelObserver()).toBeUndefined();
    expect(api.journalSpine).not.toHaveBeenCalled();
    expect(api.journalStreamDays).not.toHaveBeenCalled();

    release();
    await flush();
    expect(sentinelObserver()).toBeDefined();
    sentinelObserver()!.fire([...sentinelObserver()!.observed]);
    await flush();
    await flush();
    expect(api.journalSpine).toHaveBeenCalledWith(TODAY);
    expect(sections()).toEqual([TODAY, D1, D2]);
  });

  it("appending_days_does_not_remount_the_live_rows", async () => {
    const days = Array.from({ length: 7 }, (_, i) => `2026-11-${String(30 - i).padStart(2, "0")}`);
    api.journalSpine.mockResolvedValue(days);
    mount();
    await flush();
    const live = document.querySelector("[data-live-body]");
    expect(live).not.toBeNull();
    await loadFirstBatch();
    await flush();
    expect(sections().length).toBeGreaterThan(5);
    expect(document.querySelector("[data-live-body]")).toBe(live);
    expect(document.querySelectorAll("[data-live-body]").length).toBe(1);
  });

  it("scrolling_a_day_into_view_does_not_move_focus", async () => {
    mount();
    await loadFirstBatch();
    // No heading observer exists on the desktop: scrolling reads nothing.
    expect(headingObserver()).toBeUndefined();
    expect(focusedSlug()).toBe(TODAY);
    expect(appState.page?.slug).toBe(TODAY);
    expect(appState.editingBlockId).toBeNull();
    expect(api.openExistingPage).not.toHaveBeenCalled();
  });

  it("only_the_loading_slot_shows_a_skeleton", async () => {
    mount();
    expect(document.querySelectorAll("[data-stream-skeleton]").length).toBe(0);
    let finish: (r: StreamDayReply[]) => void = () => {};
    api.journalStreamDays.mockImplementation(() => new Promise<StreamDayReply[]>((r) => (finish = r)));
    await flush();
    sentinelObserver()!.fire([...sentinelObserver()!.observed]);
    await flush();
    await flush();
    expect(document.querySelectorAll("[data-stream-skeleton]").length).toBe(1);
    // The slot is below every day; no day body draws a placeholder.
    expect(document.querySelector("[data-stream-section] [data-stream-skeleton]")).toBeNull();

    finish([reply(D1), reply(D2)]);
    await flush();
    await flush();
    expect(document.querySelectorAll("[data-stream-skeleton]").length).toBe(0);
  });

  it("show_more_on_a_capped_day_focuses_it", async () => {
    api.journalStreamDays.mockImplementation(async (slugs: string[]) =>
      slugs.map((s) => reply(s, s === D1 ? 3 : 0)),
    );
    mount();
    await loadFirstBatch();
    const more = [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Show 3 more");
    expect(more).toBeDefined();
    more!.click();
    await flush();

    expect(focusedSlug()).toBe(D1);
    expect(appState.page?.slug).toBe(D1);
    expect(api.openExistingPage).toHaveBeenCalledWith(D1);
    expect(api.journalStreamDays).toHaveBeenCalledTimes(1);
  });

  it("the_end_of_history_says_so", async () => {
    mount();
    await loadFirstBatch();
    expect(document.querySelector("[data-stream-end]")?.textContent).toContain("Start of your journal");
  });
});
