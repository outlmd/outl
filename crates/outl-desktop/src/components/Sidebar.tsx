import {
  For,
  type JSX,
  Show,
  createEffect,
  createMemo,
  createResource,
  createSignal,
  on,
} from "solid-js";

import {
  deletePage,
  listPages,
  openJournalFor,
  openPageBySlug,
} from "@outl/shared/api/commands";
import type { PageMeta, PageView } from "@outl/shared/api/types";
import {
  DAY_LABELS_MONDAY_FIRST,
  daysInMonth,
  formatJournalSlug,
  journalSlugToDate,
  weekStartIndex,
  type WeekStart,
} from "@outl/shared/journal";
import { CalendarIcon, PageGlyph, SearchIcon } from "@outl/shared/icons";
import { createPageKey } from "@outl/shared/navigation";

import { askConfirm } from "../lib/confirm";
import { rovingKeydown } from "../lib/keyboard-reach";
import { isMac } from "../lib/palette-results";
import { openPageMenu } from "../lib/page-menu";
import { appState, setAppState } from "../lib/store";
import { dragRegion } from "../lib/window-chrome";

/**
 * Left pane — mirrors the TUI's `view::sidebar`.
 *
 * Three stacked sections, top to bottom:
 *
 *   1. **Mini-calendar.** Month view of the journal the user is
 *      currently on (or today's month if they're on a regular page).
 *      Days that have a journal `.md` get a filled dot; today is a
 *      bullseye; the day being viewed is accent-highlighted. Click
 *      any day → opens / creates that day's journal.
 *   2. **Pinned.** Pages with `pinned:: true` (the `pinned` field
 *      now rides `PageMeta` from `outl-actions`). Alphabetical.
 *   3. **Recent.** Pages the user opened most recently in this
 *      session. Tracked client-side in `localStorage` because
 *      "recent for this device" is the right scope — it's not state
 *      that should converge across devices through the op log.
 *
 * The list of journals from the previous Sidebar version is gone:
 * the calendar replaces it (clicking a date IS the journal pick).
 */
export function Sidebar(props: {
  onToday: () => void;
  onPickPage: (view: PageView) => void;
}) {
  // Slug and title ride the key: a rename keeps the page id, and the
  // list must still refetch to show the new name. `pageListRevision`
  // covers what the open page cannot say — a merge **into** the page
  // being viewed returns that same page, so nothing in the key moves
  // while the merged-away page is still listed here.
  const pageKey = () =>
    `${appState.page?.id ?? "(none)"}:${appState.page?.slug}:${appState.page?.title}:${appState.pageListRevision}`;
  const [pages, { refetch }] = createResource(pageKey, async () => {
    try {
      return await listPages();
    } catch {
      return [] as PageMeta[];
    }
  });

  // ── recent tracking ───────────────────────────────────────────
  //
  // localStorage is the right scope: "recent for this device".
  // Storing it in the op log would force the recents list to
  // converge across every device the user signs into, which is the
  // opposite of useful.
  const RECENT_KEY = "outl-desktop:recent-slugs:v1";
  const RECENT_CAP = 10;

  const [recentSlugs, setRecentSlugs] = createSignal<string[]>(loadRecent());

  function loadRecent(): string[] {
    try {
      const raw = window.localStorage.getItem(RECENT_KEY);
      if (!raw) return [];
      const parsed = JSON.parse(raw) as unknown;
      if (Array.isArray(parsed))
        return parsed.filter((x) => typeof x === "string");
      return [];
    } catch {
      return [];
    }
  }

  function pushRecent(slug: string) {
    setRecentSlugs((prev) => {
      const next = [slug, ...prev.filter((s) => s !== slug)].slice(
        0,
        RECENT_CAP,
      );
      try {
        window.localStorage.setItem(RECENT_KEY, JSON.stringify(next));
      } catch {
        /* private mode / quota — ignore */
      }
      return next;
    });
  }

  // Whenever the active page changes, push its slug onto the recents
  // queue. Keyed through `createPageKey`, which is the only thing that
  // makes "changes" true: a commit hands the store a fresh `PageMeta`
  // with the same slug, and `on()` compares nothing — so this used to
  // rewrite the array and `localStorage.setItem` it synchronously on
  // every keystroke-commit, re-rendering the list each time.
  const activeSlug = createPageKey(() => appState.page, (p) => p.slug);
  createEffect(
    on(activeSlug, (slug) => {
      if (slug) pushRecent(slug);
    }),
  );

  // ── calendar state ────────────────────────────────────────────

  /**
   * Slug of the open journal day, or `undefined` on any other page.
   * Keyed through `createPageKey` so a commit that hands the store a
   * fresh `PageMeta` for the same day does not count as a change.
   */
  const activeJournalSlug = createPageKey(
    () => appState.page,
    (p) => (p.kind === "journal" ? p.slug : null),
  );

  /**
   * Date the calendar header starts on: the open journal's day, or
   * today. `viewedMonth` is what we render, and `setViewedMonth` lets
   * the prev/next buttons shift it without changing the active page.
   */
  const activeJournalDate = createMemo(() =>
    journalSlugToDate(activeJournalSlug()),
  );

  const [viewedMonth, setViewedMonth] = createSignal<Date>(
    activeJournalDate() ?? new Date(),
  );

  // Re-anchor the calendar when the open journal day changes (another
  // day, or arriving from a non-journal page). This must depend on the
  // slug alone: reading `viewedMonth` here made every month step on a
  // journal page get undone in the same tick (#665).
  createEffect(
    on(
      activeJournalSlug,
      () => {
        const active = activeJournalDate();
        if (!active) return;
        setViewedMonth(new Date(active.getFullYear(), active.getMonth(), 1));
      },
      { defer: true },
    ),
  );

  /** Set of `YYYY-MM-DD` slugs that have a journal page. */
  const journalSlugSet = createMemo(() => {
    const s = new Set<string>();
    for (const p of pages() ?? []) {
      if (p.kind === "journal") s.add(p.slug);
    }
    return s;
  });

  async function openDay(year: number, monthIdx: number, day: number) {
    const slug = formatJournalSlug(year, monthIdx, day);
    try {
      const view = await openJournalFor(slug);
      props.onPickPage(view);
    } catch (e) {
      setAppState("lastError", e instanceof Error ? e.message : String(e));
    }
  }

  async function openSlug(slug: string) {
    try {
      const view = await openPageBySlug(slug);
      props.onPickPage(view);
    } catch (e) {
      setAppState("lastError", e instanceof Error ? e.message : String(e));
    }
  }

  // ── derived lists ─────────────────────────────────────────────

  const pinned = createMemo(() =>
    (pages() ?? [])
      .filter((p) => p.pinned)
      .sort((a, b) => a.title.localeCompare(b.title)),
  );

  const recentMetas = createMemo(() => {
    const byslug = new Map<string, PageMeta>();
    for (const p of pages() ?? []) byslug.set(p.slug, p);
    const out: PageMeta[] = [];
    for (const slug of recentSlugs()) {
      const meta = byslug.get(slug);
      if (meta) out.push(meta);
    }
    return out;
  });

  /**
   * Delete a page after confirming. Used by the hover × button on
   * Pinned / Recent rows. Journals are excluded at the call site so
   * the user can't accidentally delete a daily note from the sidebar.
   * Shared `deletePage` wrapper handles the backend round-trip +
   * returns today's journal, which we apply via `onPickPage`.
   */
  async function handleDelete(p: PageMeta) {
    const label = p.title || p.slug;
    const ok = await askConfirm({
      message:
        `Delete page "${label}"?\n\nThis removes the page and all its blocks. ` +
        `The deletion syncs to paired devices.`,
      confirmLabel: "Delete",
      label: "Delete page",
      destructive: true,
    });
    if (!ok) return;
    try {
      const view = await deletePage(p.slug);
      props.onPickPage(view);
      // Force a re-fetch of the page list so the deleted row
      // disappears from Pinned / Recent immediately.
      void refetch();
    } catch (e) {
      setAppState("lastError", e instanceof Error ? e.message : String(e));
    }
  }

  // ── rename / merge ────────────────────────────────────────────
  //
  // The dialog lives in `<AppShell />` (`appState.pageAction`), not
  // here: this column is closed on every fresh launch, and a dialog
  // mounted inside it was a door that did not exist. The rows below
  // only post the request. The list refetches off `pageListRevision`,
  // which `lib/page-actions.ts` bumps where both flows land.

  const openPageAction = (kind: "rename" | "merge", page: PageMeta) =>
    setAppState("pageAction", { kind, page });

  // ── presentation primitives ───────────────────────────────────

  /** A list row. The open page is filled with the selected token (the
   *  system accent where the webview knows it), like a Finder sidebar.
   *  Shows hover-only rename / merge / × buttons when their callback is provided,
   *  and the same three as a right-click menu. */
  function Row(props: {
    label: string;
    icon?: JSX.Element;
    active: boolean;
    onClick: () => void;
    onDelete?: () => void;
    onRename?: () => void;
    onMerge?: () => void;
  }) {
    return (
      <div
        class="group relative"
        // The hover buttons' three actions, as a native menu. A journal
        // row answers none of them, so it opens nothing.
        onContextMenu={() =>
          openPageMenu({ onRename: props.onRename, onMerge: props.onMerge, onDelete: props.onDelete })
        }
      >
        <button
          type="button"
          onClick={props.onClick}
          class="block w-full truncate rounded-sm px-3 py-[3px] pl-4 text-left text-chrome leading-[1.5] text-(--color-outl-fg-dim) hover:text-(--color-outl-fg)"
          classList={{ "bg-selected/20": props.active }}
          aria-current={props.active ? "page" : undefined}
        >
          <span
            class={
              props.active
                ? "text-(--color-outl-fg)"
                : "text-(--color-outl-fg-dim) group-hover:text-(--color-outl-fg)"
            }
          >
            {props.icon ? (
              <span class="mr-1.5 inline-flex opacity-70">{props.icon}</span>
            ) : null}
            {props.label}
          </span>
        </button>
        <div class="absolute top-1/2 right-1.5 flex -translate-y-1/2 items-center opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
          <Show when={props.onRename}>
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                props.onRename?.();
              }}
              aria-label={`Rename page "${props.label}"`}
              title="Rename page..."
              class="rounded px-1 text-chrome-secondary text-(--color-outl-fg-dimmer) hover:text-(--color-outl-fg)"
            >
              ✎
            </button>
          </Show>
          <Show when={props.onMerge}>
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                props.onMerge?.();
              }}
              aria-label={`Merge page "${props.label}" into another page`}
              title="Merge into..."
              class="rounded px-1 text-chrome-secondary text-(--color-outl-fg-dimmer) hover:text-(--color-outl-fg)"
            >
              ⇥
            </button>
          </Show>
          <Show when={props.onDelete}>
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                props.onDelete?.();
              }}
              aria-label={`Delete page "${props.label}"`}
              title="Delete page"
              class="rounded px-1 text-chrome text-(--color-outl-fg-dimmer) hover:text-(--color-outl-destructive)"
            >
              ×
            </button>
          </Show>
        </div>
      </div>
    );
  }

  function SectionHeader(props: { label: string }) {
    return (
      <div class="px-3 pb-1 text-chrome-tertiary font-medium uppercase tracking-[0.1em] text-(--color-outl-fg-dimmer)">
        {props.label}
      </div>
    );
  }

  // ── calendar render ───────────────────────────────────────────

  function Calendar() {
    const month = () => viewedMonth();
    const year = () => month().getFullYear();
    const monthIdx = () => month().getMonth();
    const monthLabel = () =>
      month().toLocaleDateString(undefined, { month: "long", year: "numeric" });
    /** Week layout owner: the global `[calendar] week_start` (issue #94).
     *  `null`/unset (or an older binary that sends no field) keeps this
     *  surface's historical Monday-first grid. */
    const weekStart = (): WeekStart => appState.workspace?.week_start ?? "monday";
    /** Header labels rotated to the configured first day. */
    const dayLabels = (): string[] =>
      weekStart() === "sunday"
        ? [...DAY_LABELS_MONDAY_FIRST.slice(6), ...DAY_LABELS_MONDAY_FIRST.slice(0, 6)]
        : [...DAY_LABELS_MONDAY_FIRST];
    /** Today, from the day clock in `<AppShell />`.
     *
     *  Two bugs in the three lines this replaced: `new Date()` in a
     *  component body is read once and never again, so a window open
     *  past midnight kept the ring on yesterday; and the browser clock
     *  is not the configured `[calendar] timezone`, so a user who set
     *  one could see the ring on the wrong day at any hour. */
    const todaySlug = () => appState.todaySlug;

    function stepMonth(delta: number) {
      const cur = month();
      setViewedMonth(new Date(cur.getFullYear(), cur.getMonth() + delta, 1));
    }

    /** Cells for the 6-row × 7-col grid, padded with `null` for
     *  empty leading / trailing days. */
    function cells(): Array<{ day: number; slug: string } | null> {
      const first = new Date(year(), monthIdx(), 1);
      const lead = weekStartIndex(first.getDay(), weekStart());
      const total = daysInMonth(year(), monthIdx());
      const out: Array<{ day: number; slug: string } | null> = [];
      for (let i = 0; i < lead; i++) out.push(null);
      for (let d = 1; d <= total; d++) {
        out.push({ day: d, slug: formatJournalSlug(year(), monthIdx(), d) });
      }
      // Pad trailing to a multiple of 7 so the grid keeps its shape
      // when the last week is short.
      while (out.length % 7 !== 0) out.push(null);
      return out;
    }

    return (
      <section class="px-3 pt-1 pb-3">
        <div class="mb-1 flex items-center justify-between">
          <button
            type="button"
            onClick={() => stepMonth(-1)}
            class="rounded px-1 py-0.5 text-chrome-secondary text-(--color-outl-fg-dimmer) hover:text-(--color-outl-fg)"
            aria-label="Previous month"
          >
            ‹
          </button>
          <button
            type="button"
            onClick={() => setViewedMonth(new Date())}
            class="rounded px-1 text-chrome-secondary font-medium text-(--color-outl-fg-dim) hover:text-(--color-outl-fg)"
            title="Jump to current month"
          >
            {monthLabel()}
          </button>
          <button
            type="button"
            onClick={() => stepMonth(1)}
            class="rounded px-1 py-0.5 text-chrome-secondary text-(--color-outl-fg-dimmer) hover:text-(--color-outl-fg)"
            aria-label="Next month"
          >
            ›
          </button>
        </div>

        <div class="grid grid-cols-7 gap-[2px] text-center text-chrome-tertiary uppercase tracking-wider text-(--color-outl-fg-dimmer)">
          <For each={dayLabels()}>
            {(d) => <div class="py-[2px]">{d}</div>}
          </For>
        </div>

        <div class="grid grid-cols-7 gap-[2px] text-center text-chrome-secondary">
          <For each={cells()}>
            {(cell) => {
              if (!cell) return <div class="h-6" aria-hidden="true" />;
              const hasJournal = () => journalSlugSet().has(cell.slug);
              const isToday = () => cell.slug === todaySlug();
              const isViewing = () =>
                appState.page?.kind === "journal" &&
                appState.page.slug === cell.slug;

              const cls = () => {
                const base =
                  "h-6 w-full rounded-sm font-mono tabular-nums leading-6 transition-colors";
                if (isViewing()) {
                  return `${base} bg-selected font-semibold text-selected-fg`;
                }
                if (isToday()) {
                  return `${base} font-semibold text-(--color-outl-fg) ring-1 ring-(--color-outl-accent)/50`;
                }
                if (hasJournal()) {
                  return `${base} text-(--color-outl-fg) active:bg-(--color-outl-bg-elev)/40`;
                }
                return `${base} text-(--color-outl-fg-dimmer) active:bg-(--color-outl-bg-elev)/40 hover:text-(--color-outl-fg-dim)`;
              };

              return (
                <button
                  type="button"
                  onClick={() => void openDay(year(), monthIdx(), cell.day)}
                  class={cls()}
                  title={cell.slug}
                >
                  {cell.day}
                </button>
              );
            }}
          </For>
        </div>
      </section>
    );
  }

  return (
    <aside
      class="flex h-full flex-col text-chrome"
      data-outl-region="sidebar"
      aria-label="Sidebar"
      onKeyDown={(e) => rovingKeydown(e, "vertical")}
    >
      {/* pt-16 clears the top-left sidebar toggle capsule
          (`<ChromeToggleBar />`), which floats over this corner, and on
          macOS the traffic lights beside it. The strip's own padding is
          where the window drags from there; the buttons inside are not. */}
      <div class="space-y-1 px-3 pt-16 pb-2" data-tauri-drag-region={dragRegion()}>
        {/* Search first, the way you start most visits. Opens the same
            palette as Cmd+P; the chord is shown so the click teaches it. */}
        <button
          type="button"
          onClick={() => setAppState("pickerOpen", true)}
          class="flex w-full items-center gap-1.5 rounded-md border border-(--color-outl-border)/60 px-2 py-1 text-left text-chrome text-(--color-outl-fg-dim) hover:text-(--color-outl-fg)"
        >
          <SearchIcon class="opacity-70" />
          Search
          <kbd class="ml-auto font-mono text-chrome-secondary text-(--color-outl-fg-dimmer)">{isMac() ? "Cmd+P" : "Ctrl+P"}</kbd>
        </button>
        <button
          type="button"
          onClick={props.onToday}
          class="w-full rounded-sm px-2 py-1 text-left text-chrome font-medium text-(--color-outl-fg) active:bg-(--color-outl-bg-elev)/40"
        >
          <CalendarIcon class="mr-1.5 opacity-70" /> Today
        </button>
      </div>

      <Calendar />

      <div class="flex-1 overflow-y-auto px-2 pb-6">
        <Show when={pinned().length > 0}>
          <section class="mb-4 mt-1">
            <SectionHeader label="Pinned" />
            <For each={pinned()}>
              {(p) => (
                <Row
                  label={p.title}
                  icon={<PageGlyph icon={p.icon} kind={p.kind} />}
                  active={appState.page?.slug === p.slug}
                  onClick={() => void openSlug(p.slug)}
                  onDelete={
                    p.kind === "journal" ? undefined : () => void handleDelete(p)
                  }
                  onRename={
                    p.kind === "journal"
                      ? undefined
                      : () => openPageAction("rename", p)
                  }
                  onMerge={
                    p.kind === "journal"
                      ? undefined
                      : () => openPageAction("merge", p)
                  }
                />
              )}
            </For>
          </section>
        </Show>

        <Show when={recentMetas().length > 0}>
          <section>
            <SectionHeader label="Recent" />
            <For each={recentMetas()}>
              {(p) => (
                <Row
                  label={p.title}
                  icon={<PageGlyph icon={p.icon} kind={p.kind} />}
                  active={appState.page?.slug === p.slug}
                  onClick={() =>
                    void (p.kind === "journal"
                      ? openJournalFor(p.slug).then(props.onPickPage)
                      : openSlug(p.slug))
                  }
                  onDelete={
                    p.kind === "journal" ? undefined : () => void handleDelete(p)
                  }
                  onRename={
                    p.kind === "journal"
                      ? undefined
                      : () => openPageAction("rename", p)
                  }
                  onMerge={
                    p.kind === "journal"
                      ? undefined
                      : () => openPageAction("merge", p)
                  }
                />
              )}
            </For>
          </section>
        </Show>

        <Show when={pinned().length === 0 && recentMetas().length === 0}>
          <div class="px-3 py-2 text-chrome-secondary text-(--color-outl-fg-dimmer)">
            Open a journal day or pin a page (<code>pinned:: true</code>) to
            populate this column.
          </div>
        </Show>
      </div>
    </aside>
  );
}
