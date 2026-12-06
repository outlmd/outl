import {
  For,
  Show,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
  type JSX,
} from "solid-js";

import { journalSpine, journalStreamDays } from "@outl/shared/api/journal-stream";
import type { BlockNode, PageMeta, PageView } from "@outl/shared/api/types";
import { whenFirstContent } from "@outl/shared/boot";
import {
  createJournalStream,
  findBlockAnchor,
  installStreamPin,
  observeSentinel,
  preserveScrollAnchor,
  syncStreamPin,
  type SentinelHandle,
} from "@outl/shared/journal-stream";

import {
  anchorSlug,
  daySnapshots,
  focusedSlug,
  resetStreamSlice,
  setAnchorSlug,
  setFocusedSlug,
} from "../lib/journal-stream-store";
import {
  activate,
  installStreamFocusEffect,
  setStreamFocusHooks,
} from "../lib/stream-focus";
import { installStreamNav } from "../lib/stream-nav";
import { setStreamPeerHooks } from "../lib/stream-peer";
import { appState } from "../lib/store";
import { StreamDay } from "./StreamDay";
import { StreamPreviewRow, type StreamIntent } from "./StreamPreviewRow";

/** Rows of the placeholder under the last loaded day. Decorative. */
const SKELETON_WIDTHS = [78, 52, 66];

function LoadingSlot() {
  return (
    <div class="animate-pulse space-y-3 py-4" aria-hidden="true" data-stream-skeleton>
      <For each={SKELETON_WIDTHS}>
        {(w) => (
          <div class="flex items-center gap-2 pl-[18px]">
            <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-(--color-outl-fg)/15" />
            <span class="h-3.5 rounded bg-(--color-outl-fg)/10" style={{ width: `${w}%` }} />
          </div>
        )}
      </For>
    </div>
  );
}

/**
 * The journal as one scroll: the day the stream was entered on sits on top
 * and the days before it follow below, loaded as the reader nears the end.
 *
 * Exactly one day is editable, the focused one (`appState.page`); every
 * other day is a read-only preview whose gestures call `activate`. Loading
 * a day writes nothing, and scrolling never moves focus. Nothing is fetched
 * before the first frame has been painted (`whenFirstContent`).
 *
 * `live` draws the focused day. It is a render prop because `<OutlineView />`
 * owns the editing callbacks that body needs.
 */
export function JournalStream(props: {
  scroller: () => HTMLElement | undefined;
  live: () => JSX.Element;
  /**
   * A day's page header. The focused day gets the real, actionable one;
   * the others the same header read-only. A render prop for the same
   * reason as `live`: `<OutlineView />` owns the callbacks.
   */
  header: (day: { page?: PageMeta; readOnly: boolean; placement: "first" | "next" }) => JSX.Element;
}) {
  const entry = appState.page?.slug ?? "";
  const model = createJournalStream({
    fetchSpine: journalSpine,
    fetchDays: journalStreamDays,
    anchorSlug: entry,
  });

  resetStreamSlice();
  setAnchorSlug(entry);
  setFocusedSlug(entry);
  installStreamFocusEffect();

  /** A day that lost focus keeps what it showed; a day never focused shows its batch. */
  const outlineOf = (slug: string): BlockNode[] | null =>
    daySnapshots().get(slug)?.outline ?? model.day(slug)?.view?.outline ?? null;

  const pageOf = (slug: string): PageMeta =>
    daySnapshots().get(slug)?.page ??
    model.day(slug)?.view?.page ??
    ({ id: "", slug, title: slug, kind: "journal" } as PageMeta);

  setStreamFocusHooks({
    dayView: (slug): PageView | undefined => {
      const snap = daySnapshots().get(slug);
      if (snap) return { page: snap.page, outline: snap.outline, backlinks: [], backlinks_order: "newest" };
      return model.day(slug)?.view ?? undefined;
    },
    onDayGone: (slug) => model.mergeSpine(model.spine().filter((s) => s !== slug)),
  });
  setStreamPeerHooks({
    mountedDays: () => [anchorSlug() ?? entry, ...model.shown()],
    refreshDays: (slugs) => model.refresh(slugs),
    refreshSpine: async () => {
      const anchor = anchorSlug() ?? entry;
      model.mergeSpine(await journalSpine(anchor));
    },
  });
  onCleanup(() => {
    setStreamFocusHooks({});
    setStreamPeerHooks(null);
    resetStreamSlice();
  });

  const [visible, setVisible] = createSignal<string[]>([]);
  const windowMap = createMemo(
    () => new Map(model.windowFor(visible(), focusedSlug()).map((w) => [w.slug, w])),
  );

  let sentinelEl: HTMLDivElement | undefined;
  let sentinel: SentinelHandle | undefined;
  let alive = true;
  let detachScroll: (() => void) | undefined;

  /** Days on screen, and the height of every mounted one for its future spacer. */
  function measure() {
    const root = props.scroller();
    if (!root) return;
    const box = root.getBoundingClientRect();
    const seen: string[] = [];
    // Spacers count too: one scrolled into view is what mounts the day.
    for (const el of root.querySelectorAll<HTMLElement>("[data-stream-section], [data-stream-spacer]")) {
      const slug = el.dataset.streamSection ?? el.dataset.streamSpacer;
      if (!slug) continue;
      const r = el.getBoundingClientRect();
      if (r.bottom >= box.top && r.top <= box.bottom) seen.push(slug);
      if (el.dataset.streamSection && slug !== anchorSlug() && r.height > 0) {
        model.setHeight(slug, Math.round(r.height));
      }
    }
    setVisible(seen);
    syncStreamPin(root);
  }

  async function loadNext() {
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
    // Before the first frame: the pinned headings are painted with it, and
    // reveals (`scrollIntoView`) must already stop below them.
    const root = props.scroller();
    if (root) {
      const unpin = installStreamPin(root);
      onCleanup(unpin);
      requestAnimationFrame(() => alive && syncStreamPin(root));
    }
    void whenFirstContent().then(() => {
      const root = props.scroller();
      if (!alive || !root || !sentinelEl) return;
      sentinel = observeSentinel(sentinelEl, root, () => void loadNext());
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
  });

  // `[` / `]`, re-anchoring when another journal day opens, and resuming
  // the focused day on back / forward all live in `stream-nav`.
  installStreamNav({
    entry,
    model,
    scroller: props.scroller,
    onReanchored: () => alive && sentinel?.rearm(),
  });

  function focusDay(slug: string, blockId: string, intent: StreamIntent) {
    const root = props.scroller();
    const move = () => void activate(slug, blockId, intent);
    if (!root) return move();
    void preserveScrollAnchor(
      root,
      () => findBlockAnchor(root, blockId),
      move,
      () => findBlockAnchor(root, blockId),
    );
  }

  function Day(p: { slug: string; hiddenRows: number; first?: boolean }) {
    const focused = () => focusedSlug() === p.slug;
    const outline = () => outlineOf(p.slug) ?? [];
    return (
      <StreamDay
        slug={p.slug}
        focused={focused()}
        first={p.first ?? false}
        header={props.header({
          page: focused() ? undefined : pageOf(p.slug),
          readOnly: !focused(),
          placement: p.first ? "first" : "next",
        })}
        hiddenRows={p.hiddenRows}
        onShowMore={() => {
          const first = outline()[0];
          if (first) focusDay(p.slug, first.id, "focus");
        }}
      >
        <Show
          when={focused()}
          fallback={
            <For each={outline()}>
              {(node) => (
                <StreamPreviewRow
                  node={node}
                  onActivate={(id, intent) => focusDay(p.slug, id, intent)}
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
    <div data-journal-stream>
      <Day slug={anchorSlug() ?? entry} hiddenRows={0} first />
      <For each={model.shown()}>
        {(slug) => (
          <Show
            when={windowMap().get(slug)?.kind !== "spacer"}
            fallback={
              <div
                data-stream-spacer={slug}
                aria-hidden="true"
                style={{ height: `${(windowMap().get(slug) as { height: number } | undefined)?.height ?? 0}px` }}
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
        <div class="py-3 pl-[18px] text-chrome-secondary text-(--color-outl-fg-dim)" role="status">
          Could not load older days.{" "}
          <button type="button" class="underline opacity-80 hover:opacity-100" onClick={() => void loadNext()}>
            Retry
          </button>
        </div>
      </Show>
      <Show when={model.exhausted()}>
        <div class="py-6 text-center text-chrome-secondary text-(--color-outl-fg-dim)" data-stream-end>
          Start of your journal
        </div>
      </Show>
      <div ref={sentinelEl} aria-hidden="true" class="h-px" />
    </div>
  );
}
