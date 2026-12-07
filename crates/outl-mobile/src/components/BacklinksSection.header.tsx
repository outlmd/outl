import { type JSX, Show } from "solid-js";

import type { BacklinkFilter } from "@outl/shared/api/backlinks";
import type { BacklinksOrder } from "@outl/shared/api/types";
import { FilterChips, backlinksCountOf } from "@outl/shared/backlink-filter";

export interface BacklinksHeaderProps {
  /** Rows on screen. */
  shown: number;
  /** Rows before the filter ("3 of 12"). */
  total: number;
  /** The filter this reply was narrowed by. The phone shows and removes; adding is desktop-only. */
  filter: BacklinkFilter;
  order: BacklinksOrder;
  /** The card's one-write guard (`ops.runReorder`): every write here goes through it. */
  run: (write: () => void | Promise<void>) => Promise<void>;
  busy: () => boolean;
  onToggleOrder: () => void | Promise<void>;
  onRemoveClause: (index: number) => void | Promise<void>;
}

/**
 * The card's header. Row 1 is the count and the direction toggle, which
 * never grows; row 2 holds the filter chips and exists only while a filter
 * is active. The × draws at chip size and borrows its 44 px hit area from
 * an invisible `after:` box (the `.outl-ref::after` pattern, `DESIGN.md`
 * Touch Targets), so a chip stays a chip.
 */
export function BacklinksHeader(props: BacklinksHeaderProps): JSX.Element {
  const filtered = () => props.filter.clauses.length > 0;
  return (
    <header class="mb-2 px-2 text-(--color-outl-fg-dim)">
      <div class="flex items-center gap-2">
        <svg
          width="14"
          height="14"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2.5"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
          <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
        </svg>
        <p class="text-caption1 font-medium uppercase tracking-wider">
          Linked from {backlinksCountOf(props.shown, props.total, filtered())}
        </p>
        {/* Direction toggle (issue #142): ↓ newest-on-top, ↑ oldest. The card
            takes one write at a time and a reorder is one, so it runs under
            the same guard as a row write. */}
        <Show when={props.shown > 0}>
          <button
            type="button"
            data-backlinks-order
            onClick={() => void props.run(props.onToggleOrder)}
            class="ml-auto flex items-center gap-1 rounded-full px-2 py-0.5 text-caption1 font-medium active:opacity-60"
          >
            <span aria-hidden="true">{props.order === "newest" ? "↓" : "↑"}</span>
            <span>{props.order === "newest" ? "Newest" : "Oldest"}</span>
          </button>
        </Show>
      </div>
      <Show when={filtered()}>
        <div class="mt-2 text-caption1">
          <FilterChips
            filter={() => props.filter}
            disabled={props.busy}
            removeClass="relative after:absolute after:left-1/2 after:top-1/2 after:h-11 after:w-11 after:-translate-x-1/2 after:-translate-y-1/2 after:content-['']"
            onRemove={(i) => void props.run(() => props.onRemoveClause(i))}
          />
        </div>
      </Show>
    </header>
  );
}
