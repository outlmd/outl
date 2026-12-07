import { FilterChips, withoutClause } from "@outl/shared/backlink-filter";

import { backlinksFilter, changeBacklinksFilter } from "../lib/backlinks-filter";

/** The header's filter button, which a removed last chip hands focus to. */
export const FILTER_BUTTON = "[data-backlinks-filter-button]";

/**
 * One chip per active clause, in the Backlinks header.
 *
 * The chips themselves are `@outl/shared`'s `<FilterChips />`, which the
 * phone renders too; this adds what is the desktop's: the × is an arrow
 * stop of the header (`data-backlinks-stop`), and removing a chip moves
 * focus to the next chip's ×, else the filter button, so the keyboard
 * never drops out of the header. The wrapper is `display: contents`, only
 * there to scope the focus lookup to this row of chips.
 */
export function BacklinkFilterChips() {
  let root!: HTMLSpanElement;

  function remove(index: number) {
    changeBacklinksFilter(withoutClause(backlinksFilter(), index));
    const xs = root.querySelectorAll<HTMLElement>("[data-chip-remove]");
    (xs[index] ?? document.querySelector<HTMLElement>(FILTER_BUTTON))?.focus();
  }

  return (
    <span ref={root} class="contents">
      <FilterChips
        filter={backlinksFilter}
        onRemove={remove}
        class="justify-end text-chrome-secondary"
        removeAttrs={{ "data-backlinks-stop": "" }}
      />
    </span>
  );
}
