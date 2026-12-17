import type { BlockRefClickHandler } from "@outl/shared/markdown";
import {
  For,
  Show,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  onMount,
  type JSX,
} from "solid-js";

import { journalSpine, journalStreamDays } from "@outl/shared/api/journal-stream";
import type { BlockNode, PageView } from "@outl/shared/api/types";
import { whenFirstContent } from "@outl/shared/boot";
import { journalHeading } from "@outl/shared/journal";
import { createPageKey } from "@outl/shared/navigation";
import {
  createJournalStream,
  findBlockAnchor,
  installStreamPin,
  observeDayHeadings,
  observeSentinel,
  preserveScrollAnchor,
  type DayHeadingsHandle,
  type SentinelHandle,
  type StreamIntent,
} from "@outl/shared/journal-stream";

import {
  saveStreamResume,
  setStreamAnchor,
  setStreamReading,
  setStreamRevealHook,
  takeStreamResume,
} from "../lib/stream-anchor";
import { createStreamFocus, type StreamFocusDeps } from "../lib/stream-focus";
import { setStreamReloadHook } from "../lib/stream-reload";
import { createViewportSettle } from "../lib/stream-viewport";
import { createEmbedResolver } from "./Journal.embeds";
import { StreamDay } from "./StreamDay";
import { StreamPreviewRow } from "./StreamPreviewRow";

/** Widths of the placeholder under the last loaded day. Decorative. */
const SKELETON_WIDTHS = [78, 52, 66];

function LoadingSlot(): JSX.Element {
  return (
    <div class="animate-pulse space-y-3 px-4 py-4" aria-hidden="true" data-stream-skeleton>
      <For each={SKELETON_WIDTHS}>
        {(w) => (
          <div class="flex items-center gap-2.5">
            <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-(--color-outl-fg)/15" />
            <span class="h-3.5 rounded bg-(--color-outl-fg)/10" style={{ width: `${w}%` }} />
          </div>
        )}
      </For>
    </div>
  );
}

export interface JournalStreamProps {
  /** The scroll container: `<main>` in `Journal`. */
  scroller: () => HTMLElement | undefined;
  /** The page on screen: the one editable day. */
  view: () => PageView | null;
  todaySlug: () => string | null;
  /** Draws the focused day. A render prop: `Journal` owns the block ops. */
  live: () => JSX.Element;
  /** `Journal`'s seams, handed to the focus module (see `StreamFocusDeps`). */
  focus: Pick<
    StreamFocusDeps,
    "editingId" | "openView" | "applyView" | "commitEdit" | "startEdit" | "toggleTodo" | "report"
  >;
  onRefClick?: (target: string) => void;
  onBlockRefClick?: BlockRefClickHandler;
  onTagClick?: (tag: string) => void;
  onLinkClick?: (href: string) => void;
}

/**
 * The journal as one scroll: the day the stream was entered on sits on top
 * and the days before it follow below, loaded as the reader nears the end.
 *
 * The rules are the desktop's, and the flow is `@outl/shared/journal-stream`'s
 * (`createJournalStream`, the sentinel, the scroll anchor). What lives here is
 * the phone's:
 *
 * - **One editable day.** Exactly one day is live, the open page. Every other
 *   day is a read-only preview whose taps call `activate`, which makes that day
 *   the open page. Loading a day writes nothing; scrolling never moves focus.
 * - **No batch while the keyboard moves.** A batch waits for `visualViewport`
 *   to stop changing (`createViewportSettle`).
 * - **Manual scroll anchoring.** WKWebView ignores `overflow-anchor`, so every
 *   change that can resize content above the reader (a spacer becoming a day,
 *   the focus swap) runs inside `preserveScrollAnchor`.
 * - **A longer lookahead.** The shared observer looks 150% of the viewport
 *   ahead; the sentinel sits one more viewport earlier so momentum scrolling
 *   does not outrun a batch.
 * - **No day headings.** The journal header names the day being read
 *   (`streamReading`), so a day is its rows and a hairline, nothing more.
 * - **Nothing before the first frame.** Observers start on `whenFirstContent`.
 */
export function JournalStream(props: JournalStreamProps): JSX.Element {
  const entry = props.view()?.page.slug ?? "";
  // Coming back from a zoom into a day the reader had tapped into: the
  // stream starts where it was, not on the day that happens to be open.
  const resumed = takeStreamResume(entry);
  const anchorStart = resumed?.anchor ?? entry;
  const [anchor, setAnchor] = createSignal(anchorStart);
  const [reading, setReading] = createSignal(entry);

  const model = createJournalStream({
    fetchSpine: journalSpine,
    fetchDays: journalStreamDays,
    anchorSlug: anchorStart,
  });

  const focus = createStreamFocus(
    {
      ...props.focus,
      view: props.view,
      anchor,
      dayView: (slug) => model.day(slug)?.view ?? undefined,
      onDayGone: (slug) => model.mergeSpine(model.spine().filter((s) => s !== slug)),
    },
    entry,
  );

  if (resumed) focus.seedSnapshot(resumed.anchorView);
  createEffect(() => setStreamAnchor(anchor()));
  createEffect(() => setStreamReading(reading()));
  onCleanup(() => {
    setStreamAnchor(null);
    setStreamReading(null);
    const kept = anchor() !== focus.focusedSlug() ? focus.snapshots().get(anchor()) : undefined;
    const focused = focus.focusedSlug();
    if (kept && focused) saveStreamResume({ anchor: anchor(), focused, anchorView: kept });
  });

  /** A day that lost focus keeps what it showed; a day never focused shows its batch. */
  const outlineOf = (slug: string): BlockNode[] =>
    focus.snapshots().get(slug)?.outline ?? model.day(slug)?.view?.outline ?? [];

  // The previews' `((ref))`s resolve through their own cache: the open
  // page's resolver is keyed to that page's slug and would drop them.
  const refs = createEmbedResolver(() => "journal-stream", {
    refCounts: false, // preview rows draw no count; the live day is `Journal`'s
  });
  createEffect(() => {
    refs.resolve(model.shown().flatMap((slug) => model.day(slug)?.view?.outline ?? []));
  });

  // A peer reload: the other mounted days, the previews that lost focus and
  // the spine can all have moved under the same ops. One batch for the days,
  // one spine read after a quiet moment.
  let spineTimer: ReturnType<typeof setTimeout> | undefined;
  setStreamReloadHook((focused) => {
    const mounted = model.shown().filter((s) => s !== focused && model.day(s)?.view);
    void model.refresh(mounted);
    void focus.refreshSnapshots(focused);
    clearTimeout(spineTimer);
    spineTimer = setTimeout(() => {
      void journalSpine(anchor())
        .then((list) => alive && model.mergeSpine(list))
        .catch(() => undefined);
    }, 500);
  });
  onCleanup(() => {
    setStreamReloadHook(null);
    clearTimeout(spineTimer);
  });

  const settle = createViewportSettle();
  const [visible, setVisible] = createSignal<string[]>([]);
  const windowMap = createMemo(
    () => new Map(model.windowFor(visible(), focus.focusedSlug()).map((w) => [w.slug, w])),
  );
  // A day back under the reader's eyes after an eviction needs its tree again.
  createEffect(() => void model.ensureLoaded(visible()));

  let sentinelEl: HTMLDivElement | undefined;
  let sentinel: SentinelHandle | undefined;
  let headings: DayHeadingsHandle | undefined;
  let alive = true;
  let detachScroll: (() => void) | undefined;

  /** Days on screen, and the height of every mounted one for its future spacer. */
  function measure() {
    const root = props.scroller();
    if (!root) return;
    const box = root.getBoundingClientRect();
    const seen: string[] = [];
    let first: HTMLElement | null = null;
    // Spacers count too: one scrolled into view is what mounts the day.
    for (const el of root.querySelectorAll<HTMLElement>("[data-stream-section], [data-stream-spacer]")) {
      const slug = el.dataset.streamSection ?? el.dataset.streamSpacer;
      if (!slug) continue;
      const r = el.getBoundingClientRect();
      if (r.bottom >= box.top && r.top <= box.bottom) {
        seen.push(slug);
        first ??= el;
      }
      if (el.dataset.streamSection && slug !== anchor() && r.height > 0) {
        model.setHeight(slug, r.height);
      }
    }
    // Mounting or unmounting a day above the reader moves what they read.
    void preserveScrollAnchor(root, () => first, () => void setVisible(seen));
  }

  async function loadNext() {
    // A batch under a moving viewport lays out twice; wait for the keyboard.
    await settle.whenSettled();
    if (!alive) return;
    const had = new Set(model.shown());
    await model.loadMore();
    if (!alive) return;
    // The batch is under the reader's eyes until a measure says otherwise;
    // mounting it now avoids a frame of empty spacers.
    const fresh = model.shown().filter((s) => !had.has(s));
    if (fresh.length > 0) setVisible((prev) => [...prev, ...fresh]);
    requestAnimationFrame(measure);
    if (!model.exhausted()) sentinel?.rearm();
  }

  onMount(() => {
    // Nothing is pinned (the pin is 0), but the scroller class is what trims
    // the cursor room to 1rem: stacked above a stream's rows the full third
    // of a screen would scroll a tapped row half out of reach.
    const pinRoot = props.scroller();
    if (pinRoot) onCleanup(installStreamPin(pinRoot));
    void whenFirstContent().then(() => {
      const root = props.scroller();
      if (!alive || !root || !sentinelEl) return;
      sentinel = observeSentinel(sentinelEl, root, () => void loadNext());
      // The observer looks at the top 30% of the scroller and reports the
      // topmost carrier there. Sections are contiguous, so that is the one
      // covering the top edge: the day being read, scrolling either way.
      headings = observeDayHeadings(root, setReading);
      for (const h of root.querySelectorAll<HTMLElement>("[data-stream-day]")) headings.observe(h);
      let frame = 0;
      const onScroll = () => {
        cancelAnimationFrame(frame);
        frame = requestAnimationFrame(measure);
      };
      root.addEventListener("scroll", onScroll, { passive: true });
      detachScroll = () => {
        cancelAnimationFrame(frame);
        root.removeEventListener("scroll", onScroll);
      };
    });
  });
  onCleanup(() => {
    alive = false;
    detachScroll?.();
    sentinel?.disconnect();
    headings?.disconnect();
    settle.dispose();
  });

  // The open page changed under the stream (the week strip, the calendar,
  // `‹ ›`, a ref): that day is the new anchor and the older days are
  // refetched. `activate` moves `focusedSlug` in the same batch as the
  // page, so a tap on a preview never lands here.
  const pageSlug = createPageKey(
    () => props.view()?.page,
    (p) => p.slug,
  );
  createEffect(
    on(
      pageSlug,
      (slug) => {
        if (!slug || slug === focus.focusedSlug()) return;
        focus.reset(slug);
        setAnchor(slug);
        setReading(slug);
        // The old offset belongs to days that are gone: left alone the
        // browser clamps it into the middle of the new day.
        props.scroller()?.scrollTo?.({ top: 0 });
        void model.reanchor(slug).then(() => {
          if (!alive) return;
          props.scroller()?.scrollTo?.({ top: 0 });
          sentinel?.rearm();
        });
      },
      { defer: true },
    ),
  );

  function focusDay(slug: string, blockId: string, intent: StreamIntent) {
    const root = props.scroller();
    const move = () => void focus.activate(slug, blockId, intent);
    if (!root) return move();
    void preserveScrollAnchor(root, () => findBlockAnchor(root, blockId), move, () =>
      findBlockAnchor(root, blockId),
    );
  }

  function scrollToDay(slug: string) {
    const root = props.scroller();
    if (!root) return;
    // The anchor is the top of the stream: back to offset 0, not to the
    // section, which sits under whatever the live day draws above it.
    if (slug === anchor()) root.scrollTo?.({ top: 0 });
    else root.querySelector<HTMLElement>(`[data-stream-section="${slug}"]`)?.scrollIntoView({ block: "start" });
    setReading(slug);
  }

  function backToFocused() {
    const slug = focus.focusedSlug();
    if (slug) scrollToDay(slug);
  }

  // The chrome asked for the day already open: the page does not change, so
  // the re-anchor above never runs. A different day is that re-anchor's job.
  setStreamRevealHook((slug) => {
    if (slug === focus.focusedSlug()) scrollToDay(slug);
  });
  onCleanup(() => setStreamRevealHook(null));

  const readingAway = () => reading() !== focus.focusedSlug();
  const focusedTitle = () => {
    const slug = focus.focusedSlug();
    return (slug && journalHeading(slug, props.todaySlug())?.title) || slug;
  };

  function Day(p: { slug: string; hiddenRows: number }): JSX.Element {
    const focused = () => focus.focusedSlug() === p.slug;
    return (
      <StreamDay
        slug={p.slug}
        todaySlug={props.todaySlug()}
        focused={focused()}
        hiddenRows={p.hiddenRows}
        observe={(el) => headings?.observe(el)}
        unobserve={(el) => headings?.unobserve(el)}
        onShowMore={() => {
          const first = outlineOf(p.slug)[0];
          if (first) focusDay(p.slug, first.id, "focus");
        }}
      >
        <Show
          when={focused()}
          fallback={
            <For each={outlineOf(p.slug)}>
              {(node) => (
                <StreamPreviewRow
                  node={node}
                  embeds={refs.embeds()}
                  pageEmbeds={refs.pageEmbeds()}
                  onActivate={(id, intent) => focusDay(p.slug, id, intent)}
                  onRefClick={props.onRefClick}
                  onBlockRefClick={props.onBlockRefClick}
                  onTagClick={props.onTagClick}
                  onLinkClick={props.onLinkClick}
                />
              )}
            </For>
          }
        >
          {props.live()}
        </Show>
      </StreamDay>
    );
  }

  return (
    <div data-journal-stream class="relative">
      {/* Zero height, so showing it never moves a line of text. Scrolling
          never moves focus, so this is the way back to the day a tap would
          write to (the report behind #364: stopping on the wrong day). */}
      <div class="sticky top-2 z-20 h-0 overflow-visible">
        <Show when={readingAway()}>
          <div class="flex justify-center">
            <button
              type="button"
              data-stream-back
              onClick={backToFocused}
              class="rounded-full bg-(--color-outl-bg-elev)/95 px-3 py-1.5 text-footnote font-medium text-(--color-outl-accent) shadow-[var(--shadow-capsule)] active:opacity-60"
            >
              Back to {focusedTitle()}
            </button>
          </div>
        </Show>
      </div>
      <Day slug={anchor()} hiddenRows={0} />
      <For each={model.shown()}>
        {(slug) => (
          <Show
            when={windowMap().get(slug)?.kind !== "spacer" && model.day(slug)?.status !== "evicted"}
            fallback={
              // Also what an evicted day under the reader's eyes shows until
              // its refetch lands: an empty section would collapse under the
              // finger and be measured at that height.
              <div
                data-stream-spacer={slug}
                aria-hidden="true"
                style={{ height: `${model.spacerHeight(slug)}px` }}
              />
            }
          >
            <Day slug={slug} hiddenRows={model.day(slug)?.hiddenRows ?? 0} />
          </Show>
        )}
      </For>
      <Show when={model.loading()}>
        <LoadingSlot />
      </Show>
      <Show when={model.error()}>
        <div class="px-4 py-3 text-footnote text-(--color-outl-fg-dim)" role="status">
          Could not load older days.{" "}
          <button type="button" class="underline active:opacity-60" onClick={() => void loadNext()}>
            Retry
          </button>
        </div>
      </Show>
      <Show when={model.exhausted()}>
        <div class="py-6 text-center text-footnote text-(--color-outl-fg-dim)" data-stream-end>
          Start of your journal
        </div>
      </Show>
      {/* One viewport before the end of the content, on top of the shared
          observer's own 150% lookahead: momentum scrolling on iOS covers a
          screen in under a second, and a batch is a round trip. `max` keeps
          it inside a stream shorter than one screen. */}
      <div
        ref={sentinelEl}
        aria-hidden="true"
        data-stream-sentinel
        class="pointer-events-none absolute left-0 top-[max(0px,calc(100%-100dvh))] h-px w-px"
      />
    </div>
  );
}

/**
 * `Journal`'s one entry point: the stream while `enabled`, else the open
 * day alone. `live` is the same render prop either way, so what draws the
 * day, and what its blocks do, does not depend on the mode.
 */
export function JournalDays(props: JournalStreamProps & { enabled: () => boolean }): JSX.Element {
  return (
    <Show when={props.enabled()} fallback={props.live()}>
      <JournalStream {...props} />
    </Show>
  );
}
