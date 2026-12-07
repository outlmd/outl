import { For } from "solid-js";

import { clauseLabel, withoutClause } from "@outl/shared/backlink-filter";

import { backlinksFilter, changeBacklinksFilter } from "../lib/backlinks-filter";
import { filterChipClass } from "../lib/chrome-classes";

/** The header's filter button, which a removed last chip hands focus to. */
export const FILTER_BUTTON = "[data-backlinks-filter-button]";

/**
 * One chip per active clause, in the Backlinks header.
 *
 * An include chip is the selected look, an exclude chip is neutral with a
 * leading "not ": polarity is **text**, not only colour, and not the
 * destructive token, which means "cannot be undone" (`DESIGN.md`) while
 * an exclude chip is undone with one ×. The × is an arrow stop of the
 * header (`data-backlinks-stop`); removing a chip moves focus to the next
 * chip's ×, else the filter button, so the keyboard never drops out of
 * the header.
 */
export function BacklinkFilterChips() {
  let root!: HTMLSpanElement;

  function remove(index: number) {
    changeBacklinksFilter(withoutClause(backlinksFilter(), index));
    const xs = root.querySelectorAll<HTMLElement>("[data-chip-remove]");
    (xs[index] ?? document.querySelector<HTMLElement>(FILTER_BUTTON))?.focus();
  }

  return (
    <span ref={root} class="flex min-w-0 flex-wrap items-center justify-end gap-1.5 text-chrome-secondary">
      <For each={backlinksFilter().clauses}>
        {(clause, i) => (
          <span
            data-backlink-chip
            data-exclude={clause.exclude ? "" : undefined}
            class={`flex items-center gap-1 ${filterChipClass(clause.exclude ? "exclude" : "on")}`}
          >
            <span>
              {clause.exclude ? "not " : ""}
              {clauseLabel(clause)}
            </span>
            <button
              type="button"
              data-chip-remove
              data-backlinks-stop=""
              aria-label={`Remove filter ${clauseLabel(clause)}`}
              onClick={() => remove(i())}
              class="rounded px-0.5 opacity-70 hover:opacity-100"
            >
              ×
            </button>
          </span>
        )}
      </For>
    </span>
  );
}
