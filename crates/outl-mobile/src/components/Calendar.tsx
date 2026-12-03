import { For, Show, createMemo, createResource, createSignal } from "solid-js";
import {
  DAY_LABELS,
  MONTH_NAMES,
  nextMonth,
  parseJournalSlug,
  prevMonth,
  type WeekStart,
} from "@outl/shared/journal";
import { monthGrid } from "@outl/shared/date-picker";
import { workspaceStats } from "@outl/shared/api/commands";
import { createSheetDrag } from "../lib/sheet-drag";

interface CalendarProps {
  open: boolean;
  /** Slug of currently displayed journal (`YYYY-MM-DD`), or `null` for
   *  a non-journal page. The matching day is highlighted as
   *  "selected" in the grid. */
  selectedSlug: string | null;
  /** Today's slug, resolved by the parent so the header and calendar
   *  can't disagree on what "today" means (midnight rollover). The
   *  only "today" this sheet knows: never the webview's `new Date()`,
   *  whose zone is not the backend's `[calendar] timezone`. */
  todaySlug: string | null;
  /** A heading for a sheet opened for something other than
   *  navigation, e.g. the `/date` picker's "Insert a date". */
  title?: string;
  onClose: () => void;
  /** User picked a date. `slug` is `YYYY-MM-DD`. The parent is
   *  responsible for opening the journal (creating it on demand if
   *  the day has no entry yet). */
  onPick: (slug: string) => void;
}

/**
 * Bottom-sheet mini-calendar. Navigates month-by-month and emits a
 * `YYYY-MM-DD` slug on tap. Today and the currently-viewed day are
 * highlighted distinctly; tapping the month/year label snaps the
 * grid back to today's month for quick orientation.
 *
 * Design intent mirrors iOS Calendar / Day One: chevron-based nav,
 * rounded "pill" day cells, accent fill for "selected" and accent
 * text for "today". Drag-to-dismiss handle matches the existing
 * `PageSwitcher` sheet so the two sheets feel like one family.
 */
export function Calendar(props: CalendarProps) {
  // Before `today_slug` resolves there is no month to show yet; the
  // memo below the reopen one realigns once it does, unless the user
  // already moved. 1970-01 is a placeholder, never "today".
  const initial =
    parseJournalSlug(props.selectedSlug) ?? parseJournalSlug(props.todaySlug);
  const [year, setYear] = createSignal(initial?.year ?? 1970);
  const [month, setMonth] = createSignal(initial?.monthIndex ?? 0);
  /** The month shown came from a real day, or from the user's chevrons. */
  let anchored = initial !== null;
  const showMonth = (p: { year: number; monthIndex: number }) => {
    setYear(p.year);
    setMonth(p.monthIndex);
  };

  // Week layout owner: the global `[calendar] week_start` (issue #94).
  // Read when the sheet opens — the sheet is the only consumer, so a
  // boot-time fetch would pay the round trip for a screen most sessions
  // never open. An unresolved read, `null` (unset), or an older backend
  // keeps the phone's historical Sunday-first grid.
  const [stats] = createResource(() => props.open, (open) =>
    open ? workspaceStats() : null,
  );
  const weekStart = (): WeekStart => stats()?.week_start ?? "sunday";
  /** Header labels rotated to the configured first day. */
  const dayLabels = (): string[] =>
    weekStart() === "monday"
      ? [...DAY_LABELS.slice(1), DAY_LABELS[0]!]
      : [...DAY_LABELS];

  // When the sheet reopens (e.g. user changed day via the title's ‹ › and
  // tapped the calendar icon again), realign the visible month to the
  // current view's context so the user lands where they expect.
  let lastOpen = props.open;
  createMemo(() => {
    if (props.open && !lastOpen) {
      const next =
        parseJournalSlug(props.selectedSlug) ??
        parseJournalSlug(props.todaySlug);
      anchored = next !== null;
      if (next) {
        showMonth(next);
      }
    }
    lastOpen = props.open;
  });

  // `today_slug` can resolve after the sheet opened on the placeholder
  // (a failed first read retried on foreground): move to its month then,
  // which the reopen memo above cannot, since the sheet did not reopen.
  createMemo(() => {
    const today = parseJournalSlug(props.todaySlug);
    if (anchored || !today) return;
    anchored = true;
    showMonth(today);
  });

  // The grid is `@outl/shared/date-picker`'s `monthGrid`, the declared
  // mirror of `outl_actions::date_picker::month_grid`, so this sheet lays
  // out the weeks the TUI and the desktop's `/date` picker do.
  const days = createMemo(() =>
    monthGrid(year(), month(), weekStart())
      .flat()
      .map((slug) => (slug === null ? null : { day: Number(slug.slice(8)), slug })),
  );

  function stepMonth(dir: -1 | 1) {
    anchored = true;
    const next =
      dir === -1 ? prevMonth(year(), month()) : nextMonth(year(), month());
    showMonth(next);
  }

  function jumpToTodayMonth() {
    const today = parseJournalSlug(props.todaySlug);
    if (!today) return;
    showMonth(today);
  }

  // Sheet drag-to-dismiss — same hook the PageSwitcher uses so the
  // gesture feels identical across every bottom sheet.
  const drag = createSheetDrag(() => props.onClose());

  return (
    <Show when={props.open}>
      <div
        class="fixed inset-0 z-50 bg-black/40 backdrop-blur-md outl-fade-in"
        onClick={props.onClose}
      />
      <div
        class="outl-sheet-up fixed inset-x-0 bottom-0 z-50 flex flex-col overflow-hidden rounded-t-2xl bg-(--color-outl-bg)/85 shadow-2xl backdrop-blur-2xl backdrop-saturate-150"
        style={{
          "max-height": "calc(100dvh - max(var(--safe-area-inset-top), 12px))",
          "padding-bottom": "var(--safe-area-inset-bottom)",
          transform: `translateY(${drag.translateY()}px)`,
          transition: drag.dragging()
            ? "none"
            : "transform 220ms var(--ease-spring-in)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <header class="outl-chrome-type flex items-center gap-3 px-4 py-3">
          <span
            class="mx-auto block h-3 w-16 cursor-grab py-1 active:cursor-grabbing"
            style={{ "touch-action": "none" }}
            onPointerDown={drag.onPointerDown}
            onPointerMove={drag.onPointerMove}
            onPointerUp={drag.onPointerUp}
            onPointerCancel={drag.onPointerCancel}
            aria-label="Drag to close"
            role="button"
          >
            <span
              aria-hidden="true"
              class="block h-1 w-10 mx-auto rounded-full bg-(--color-outl-border)"
            />
          </span>
        </header>

        <Show when={props.title}>
          <h2 class="px-5 pb-1 text-center text-footnote font-medium text-(--color-outl-fg-dim)">
            {props.title}
          </h2>
        </Show>

        <div class="flex items-center justify-between px-5 pb-3">
          <button
            type="button"
            aria-label="Previous month"
            onClick={() => stepMonth(-1)}
            class="rounded-full p-2 text-(--color-outl-accent) active:opacity-50"
          >
            <svg
              width="20"
              height="20"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.5"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <path d="M15 18l-6-6 6-6" />
            </svg>
          </button>
          <button
            type="button"
            onClick={jumpToTodayMonth}
            class="text-body font-semibold tabular-nums active:opacity-60"
          >
            {MONTH_NAMES[month()]} {year()}
          </button>
          <button
            type="button"
            aria-label="Next month"
            onClick={() => stepMonth(1)}
            class="rounded-full p-2 text-(--color-outl-accent) active:opacity-50"
          >
            <svg
              width="20"
              height="20"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.5"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <path d="M9 18l6-6-6-6" />
            </svg>
          </button>
        </div>

        <div class="mx-auto grid w-full max-w-[28rem] grid-cols-7 gap-1 px-3 pb-1 text-center text-caption2 font-medium uppercase tracking-wider text-(--color-outl-fg-dim)">
          <For each={dayLabels()}>{(d) => <div>{d}</div>}</For>
        </div>

        <div class="ios-scroll mx-auto grid min-h-0 w-full max-w-[28rem] flex-1 grid-cols-7 gap-1 overflow-y-auto px-3 pb-5">
          <For each={days()}>
            {(cell) => {
              if (!cell) return <div class="aspect-square" />;
              const isToday = cell.slug === props.todaySlug;
              const isSelected = cell.slug === props.selectedSlug;
              return (
                <button
                  type="button"
                  onClick={() => props.onPick(cell.slug)}
                  class="relative flex aspect-square items-center justify-center rounded-full text-subheadline tabular-nums active:opacity-50"
                  classList={{
                    "bg-(--color-outl-accent) text-(--color-outl-accent-fg) font-semibold":
                      isSelected,
                    "text-(--color-outl-accent) font-semibold":
                      isToday && !isSelected,
                  }}
                >
                  {cell.day}
                  {/* Apple Calendar–style "today marker": a small dot
                      under the number, always visible regardless of
                      which day is currently selected. White on the
                      selected pill, accent purple otherwise. The
                      Calendar.tsx selected-pill state used to swallow
                      the today highlight (accent text → white text on
                      accent bg, indistinguishable from any other
                      selected day); this dot keeps "today" findable in
                      every state. */}
                  <Show when={isToday}>
                    <span
                      aria-hidden="true"
                      class="absolute h-1 w-1 rounded-full"
                      classList={{
                        "bg-(--color-outl-accent-fg)": isSelected,
                        "bg-(--color-outl-accent)": !isSelected,
                      }}
                      style="bottom: 4px;"
                    />
                  </Show>
                </button>
              );
            }}
          </For>
        </div>
      </div>
    </Show>
  );
}
