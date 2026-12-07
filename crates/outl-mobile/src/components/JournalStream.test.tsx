/**
 * The mobile journal stream: the days before the open one, below it, in the
 * same scroll. What these pin is the phone's half (previews that cannot be
 * mistaken for the open page, the tap that moves focus, the reanchor on a
 * day change, the keyboard holding a batch back). The flow itself
 * (single-flight, the cursor, eviction) is `@outl/shared/journal-stream`'s
 * and tested there.
 */
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, PageView } from "@outl/shared/api/types";

vi.mock("../lib/haptics", () => ({ haptic: () => {} }));
vi.mock("@outl/shared/boot", () => ({ whenFirstContent: () => Promise.resolve() }));

const journalSpine = vi.fn();
const journalStreamDays = vi.fn();
vi.mock("@outl/shared/api/journal-stream", () => ({
  journalSpine: (before: string) => journalSpine(before),
  journalStreamDays: (slugs: string[]) => journalStreamDays(slugs),
}));
const openExistingPage = vi.fn();
vi.mock("@outl/shared/api/graph", () => ({
  openExistingPage: (slug: string) => openExistingPage(slug),
}));
vi.mock("@outl/shared/api/commands", () => ({
  resolveEmbeds: () => Promise.resolve({}),
  resolvePageEmbeds: () => Promise.resolve({}),
}));

import { revealStreamDay, streamReading } from "../lib/stream-anchor";
import { JournalStream, type JournalStreamProps } from "./JournalStream";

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

const reply = (slug: string, text: string) => ({
  slug,
  view: day(slug, [block(`b-${slug}`, text)]),
  hidden_rows: 0,
});

/** Records every observer so a test can fire the one it cares about. */
const observers: { cb: IntersectionObserverCallback; options?: IntersectionObserverInit; els: Element[] }[] = [];
class FakeIO {
  entry: (typeof observers)[number];
  constructor(cb: IntersectionObserverCallback, options?: IntersectionObserverInit) {
    this.entry = { cb, options, els: [] };
    observers.push(this.entry);
  }
  observe(el: Element) {
    this.entry.els.push(el);
  }
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return [];
  }
}

function enterSentinel() {
  const io = observers.find((o) => o.options?.rootMargin?.includes("150%"));
  if (!io) throw new Error("sentinel observer not created yet");
  io.cb([{ isIntersecting: true, target: io.els[0] } as unknown as IntersectionObserverEntry], {} as IntersectionObserver);
}

const flush = async () => {
  for (let i = 0; i < 6; i++) await Promise.resolve();
};

let dispose: (() => void) | undefined;
let host: HTMLElement;

function mount(opts: { slug?: string; focus?: Partial<JournalStreamProps["focus"]> } = {}) {
  const slug = opts.slug ?? "2026-12-06";
  const [view, setView] = createSignal<PageView | null>(day(slug, [block("t1", "today")]));
  const openView = vi.fn((v: PageView) => setView(v));
  const focus = {
    editingId: () => null,
    openView,
    applyView: vi.fn(),
    commitEdit: vi.fn(async () => true),
    startEdit: vi.fn(),
    toggleTodo: vi.fn(),
    report: vi.fn(),
    ...opts.focus,
  } satisfies JournalStreamProps["focus"];
  dispose = render(
    () => (
      <JournalStream
        scroller={() => host}
        view={view}
        todaySlug={() => "2026-12-06"}
        live={() => <div data-live>live day</div>}
        focus={focus}
      />
    ),
    host,
  );
  return { setView, focus: { ...focus, openView } };
}

beforeEach(() => {
  observers.length = 0;
  vi.stubGlobal("IntersectionObserver", FakeIO);
  host = document.createElement("div");
  document.body.appendChild(host);
  journalSpine.mockReset();
  journalStreamDays.mockReset();
  openExistingPage.mockReset();
  journalSpine.mockResolvedValue(["2026-12-05", "2026-12-04"]);
  journalStreamDays.mockImplementation(async (slugs: string[]) =>
    slugs.map((s) => reply(s, `text of ${s}`)),
  );
  openExistingPage.mockImplementation(async (slug: string) => day(slug, [block(`b-${slug}`, `text of ${slug}`)]));
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  host.remove();
  vi.unstubAllGlobals();
  vi.useRealTimers();
  Object.defineProperty(window, "visualViewport", { value: undefined, configurable: true });
});

describe("JournalStream", () => {
  it("shows_the_open_day_live_and_loads_older_days_as_previews_on_demand", async () => {
    mount();
    await flush();
    expect(host.querySelector("[data-live]")).not.toBeNull();
    expect(journalStreamDays).not.toHaveBeenCalled();

    enterSentinel();
    await vi.waitFor(() => expect(journalStreamDays).toHaveBeenCalledWith(["2026-12-05", "2026-12-04"]));
    await vi.waitFor(() => expect(host.textContent).toContain("text of 2026-12-05"));
    expect(host.querySelectorAll("[data-stream-section]")).toHaveLength(3);
  });

  it("a_preview_is_never_mistaken_for_a_block_of_the_open_page", async () => {
    mount();
    await flush();
    enterSentinel();
    await vi.waitFor(() => expect(host.textContent).toContain("text of 2026-12-05"));
    expect(host.querySelector('[data-stream-block-id="b-2026-12-05"]')).not.toBeNull();
    expect(host.querySelector("[data-block-id]")).toBeNull();
  });

  it("tap_on_preview_focuses_that_day", async () => {
    const { focus } = mount();
    await flush();
    enterSentinel();
    await vi.waitFor(() => expect(host.textContent).toContain("text of 2026-12-05"));

    const row = host.querySelector('[data-stream-block-id="b-2026-12-05"]')!;
    (row.firstElementChild as HTMLElement).click();

    expect(focus.openView).toHaveBeenCalledTimes(1);
    expect(focus.openView.mock.calls[0][0].page.slug).toBe("2026-12-05");
    expect(focus.startEdit).toHaveBeenCalledWith("b-2026-12-05", "text of 2026-12-05");
    expect(openExistingPage).toHaveBeenCalledWith("2026-12-05");
    // The day that lost focus now draws a preview of what it showed.
    await flush();
    expect(host.querySelector('[data-stream-block-id="t1"]')).not.toBeNull();
    expect(host.querySelector("[data-live]")).not.toBeNull();
  });

  it("week_strip_tap_reanchors_the_stream", async () => {
    const { setView } = mount();
    await flush();
    enterSentinel();
    await vi.waitFor(() => expect(host.textContent).toContain("text of 2026-12-05"));
    journalSpine.mockClear();
    journalSpine.mockResolvedValue(["2026-11-29"]);

    // What `openView` does when the user taps another day of the week strip.
    setView(day("2026-12-01", [block("n1", "picked")]));
    await flush();

    expect(journalSpine).toHaveBeenCalledWith("2026-12-01");
    expect(host.querySelector('[data-stream-section="2026-12-05"]')).toBeNull();
    expect(host.querySelector('[data-stream-section="2026-12-01"]')).not.toBeNull();
  });

  it("reanchor_scrolls_the_scroller_back_to_the_top", async () => {
    const { setView } = mount();
    await flush();
    const scrollTo = vi.fn();
    (host as unknown as { scrollTo: unknown }).scrollTo = scrollTo;
    journalSpine.mockResolvedValue(["2026-11-29"]);

    setView(day("2026-12-01", [block("n1", "picked")]));
    await flush();

    expect(scrollTo).toHaveBeenCalledWith({ top: 0 });
  });

  it("keyboard_open_does_not_trigger_a_batch", async () => {
    vi.useFakeTimers();
    const vv = new EventTarget();
    Object.defineProperty(window, "visualViewport", { value: vv, configurable: true });
    mount();
    await vi.advanceTimersByTimeAsync(300);

    // The keyboard starts animating, and the reader is at the end of the day.
    vv.dispatchEvent(new Event("resize"));
    enterSentinel();
    await vi.advanceTimersByTimeAsync(100);
    expect(journalStreamDays).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(250);
    expect(journalStreamDays).toHaveBeenCalledTimes(1);
  });

  it("the_sentinel_sits_a_viewport_ahead_of_the_end_for_momentum_scrolling", async () => {
    mount();
    await flush();
    const sentinel = host.querySelector<HTMLElement>("[data-stream-sentinel]")!;
    expect(sentinel.className).toContain("100dvh");
  });

  it("a_day_draws_no_heading_the_journal_header_names_it", async () => {
    mount();
    await flush();
    enterSentinel();
    await vi.waitFor(() => expect(host.textContent).toContain("text of 2026-12-05"));
    const sections = [...host.querySelectorAll<HTMLElement>("[data-stream-section]")];
    expect(sections.length).toBeGreaterThan(1);
    for (const section of sections) {
      // The section itself carries the day: nothing drawn, nothing pinned.
      expect(section.dataset.streamDay).toBe(section.dataset.streamSection);
      expect(section.querySelector("h2, [data-stream-title], [data-stream-date]")).toBeNull();
      expect(section.querySelector("[data-stream-pin], .outl-stream-pin")).toBeNull();
    }
    // Still named for assistive tech.
    const older = host.querySelector<HTMLElement>('[data-stream-section="2026-12-05"]')!;
    expect(older.getAttribute("aria-label")).toContain("December 5, 2026");
    // The scroller class stays (it trims the cursor room); the pin is 0.
    expect(host.classList.contains("outl-stream-scroller")).toBe(true);
    expect(host.style.getPropertyValue("--outl-stream-pin")).toBe("0px");
  });

  it("the_day_being_read_is_published_for_the_chrome_and_cleared_on_unmount", async () => {
    mount();
    await flush();
    enterSentinel();
    await vi.waitFor(() => expect(host.textContent).toContain("text of 2026-12-05"));
    expect(streamReading()).toBe("2026-12-06");

    const days = observers.find((o) => o.options?.rootMargin === "0px 0px -70% 0px")!;
    const older = host.querySelector<HTMLElement>('[data-stream-day="2026-12-05"]')!;
    days.cb([{ isIntersecting: true, target: older } as unknown as IntersectionObserverEntry], {} as IntersectionObserver);
    await flush();
    expect(streamReading()).toBe("2026-12-05");

    dispose?.();
    dispose = undefined;
    expect(streamReading()).toBeNull();
  });

  it("asking_for_the_open_day_scrolls_back_to_it", async () => {
    mount();
    await flush();
    enterSentinel();
    await vi.waitFor(() => expect(host.textContent).toContain("text of 2026-12-05"));
    const days = observers.find((o) => o.options?.rootMargin === "0px 0px -70% 0px")!;
    const older = host.querySelector<HTMLElement>('[data-stream-day="2026-12-05"]')!;
    days.cb([{ isIntersecting: true, target: older } as unknown as IntersectionObserverEntry], {} as IntersectionObserver);
    await flush();

    const scrollTo = vi.fn();
    host.scrollTo = scrollTo as unknown as typeof host.scrollTo;
    // Another day is the re-anchor's job, not the reveal's.
    revealStreamDay("2026-12-05");
    expect(scrollTo).not.toHaveBeenCalled();

    revealStreamDay("2026-12-06");
    expect(scrollTo).toHaveBeenCalledWith({ top: 0 });
    expect(streamReading()).toBe("2026-12-06");
  });

  it("the_back_button_appears_only_when_the_reader_is_on_another_day", async () => {
    mount();
    await flush();
    enterSentinel();
    await vi.waitFor(() => expect(host.textContent).toContain("text of 2026-12-05"));
    expect(host.querySelector("[data-stream-back]")).toBeNull();

    const headings = observers.find((o) => o.options?.rootMargin === "0px 0px -70% 0px")!;
    const older = host.querySelector<HTMLElement>('[data-stream-day="2026-12-05"]')!;
    headings.cb([{ isIntersecting: true, target: older } as unknown as IntersectionObserverEntry], {} as IntersectionObserver);
    await flush();
    expect(host.querySelector("[data-stream-back]")?.textContent).toContain("Back to");
  });

  it("an_empty_open_day_still_shows_the_older_ones", async () => {
    const [view] = createSignal<PageView | null>(day("2026-12-06", []));
    dispose = render(
      () => (
        <JournalStream
          scroller={() => host}
          view={view}
          todaySlug={() => "2026-12-06"}
          live={() => <div data-live>start writing</div>}
          focus={{
            editingId: () => null,
            openView: vi.fn(),
            applyView: vi.fn(),
            commitEdit: vi.fn(async () => true),
            startEdit: vi.fn(),
            toggleTodo: vi.fn(),
            report: vi.fn(),
          }}
        />
      ),
      host,
    );
    await flush();
    enterSentinel();
    await vi.waitFor(() => expect(host.textContent).toContain("text of 2026-12-05"));
  });
});
