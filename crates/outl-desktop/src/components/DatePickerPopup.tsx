import { For } from "solid-js";

import { monthGrid } from "@outl/shared/date-picker";
import {
  DAY_LABELS_MONDAY_FIRST,
  MONTH_NAMES,
  journalHeading,
  parseJournalSlug,
  type WeekStart,
} from "@outl/shared/journal";

/**
 * The `/date` picker's grid, anchored under the block's textarea in the
 * same shell as the autocomplete popups (`SuggestPopups.tsx`).
 *
 * Pure view: the cursor, today and the week start are props, and the
 * month shown is the cursor's. The keys live in `block-date-pick.ts`.
 *
 * `mousedown` is default-prevented on the whole popup, not only on
 * the days: a press anywhere in it (the month label, a weekday header,
 * a blank cell, the gap between cells, the key hints) would otherwise
 * blur the textarea, and its `onBlur` closes the picker, commits the
 * block and drops out of Insert. A day is then picked on `click`.
 *
 * Focus stays in the textarea, so moving the cursor changes nothing a
 * screen reader follows; the `role="status"` line is what announces the
 * day Enter would insert.
 *
 * Not shared with the sidebar's `Calendar()` (that one navigates and
 * marks days with a journal); folding the two together is a follow-up.
 */
export function DatePickerPopup(props: {
  cursor: string;
  todaySlug: string | null;
  weekStart: WeekStart;
  onPick: (slug: string) => void;
}) {
  const parts = () => parseJournalSlug(props.cursor);
  const label = () => {
    const p = parts();
    return p ? `${MONTH_NAMES[p.monthIndex]} ${p.year}` : "";
  };
  const rows = () => {
    const p = parts();
    return p ? monthGrid(p.year, p.monthIndex, props.weekStart) : [];
  };
  const cursorLabel = () => {
    const h = journalHeading(props.cursor, props.todaySlug);
    return h ? `${h.title}, ${h.date}` : props.cursor;
  };
  const dayLabels = (): string[] =>
    props.weekStart === "sunday"
      ? [...DAY_LABELS_MONDAY_FIRST.slice(6), ...DAY_LABELS_MONDAY_FIRST.slice(0, 6)]
      : [...DAY_LABELS_MONDAY_FIRST];

  const dayClass = (slug: string) => {
    const base = "h-7 w-full rounded-sm font-mono tabular-nums leading-7 transition-colors";
    if (slug === props.cursor) {
      return `${base} bg-selected font-semibold text-selected-fg`;
    }
    if (slug === props.todaySlug) {
      return `${base} font-semibold text-(--color-outl-fg) ring-1 ring-(--color-outl-accent)/50`;
    }
    return `${base} text-(--color-outl-fg) active:bg-(--color-outl-fg)/5`;
  };

  return (
    <div
      role="dialog"
      aria-label="Insert a date"
      onMouseDown={(e) => e.preventDefault()}
      class="absolute top-full left-0 z-30 mt-1 w-64 rounded-pop border border-(--color-outl-border)/60 bg-(--color-outl-bg-elev) p-2 text-chrome-secondary shadow-pop"
    >
      <div class="mb-1 text-center font-medium text-(--color-outl-fg-dim)">{label()}</div>
      <div role="status" aria-live="polite" class="sr-only">
        {cursorLabel()}
      </div>
      <div class="grid grid-cols-7 gap-[2px] text-center text-chrome-tertiary uppercase tracking-wider text-(--color-outl-fg-dimmer)">
        <For each={dayLabels()}>{(d) => <div class="py-[2px]">{d}</div>}</For>
      </div>
      <div class="grid grid-cols-7 gap-[2px] text-center">
        <For each={rows().flat()}>
          {(slug) =>
            slug === null ? (
              <div class="h-7" aria-hidden="true" />
            ) : (
              <button
                type="button"
                data-slug={slug}
                data-cursor={slug === props.cursor ? "true" : undefined}
                aria-current={slug === props.todaySlug ? "date" : undefined}
                title={slug}
                class={dayClass(slug)}
                onClick={() => props.onPick(slug)}
              >
                {Number(slug.slice(8))}
              </button>
            )
          }
        </For>
      </div>
      <div class="mt-2 text-center text-chrome-tertiary text-(--color-outl-fg-dimmer)">
        ←/→ day · ↑/↓ week · PgUp/PgDn month · t today · Enter pick · Esc close
      </div>
    </div>
  );
}
