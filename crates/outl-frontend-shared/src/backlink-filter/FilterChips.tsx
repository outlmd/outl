import { For, type JSX } from "solid-js";

import type { BacklinkFilter } from "../api/backlinks";
import { clauseLabel, filterChipClass } from "./chips";

export interface FilterChipsProps {
  /** Accessor, never a value: a destructured prop freezes in Solid. */
  filter: () => BacklinkFilter;
  onRemove: (index: number) => void;
  /** Disables every × (a write is in flight). */
  disabled?: () => boolean;
  /** Classes on the row of chips. */
  class?: string;
  /** Extra classes on each ×: the phone adds its 44 px hit area here. */
  removeClass?: string;
  /** Extra attributes on each × (the desktop's keyboard-stop marker). */
  removeAttrs?: Record<string, string>;
}

/**
 * One chip per active clause. An include chip is the accent look, an
 * exclude chip is neutral with a leading "not ": polarity is **text**, not
 * only colour. The DOM contract (`data-backlink-chip`, `data-exclude`,
 * `data-chip-remove`, `aria-label="Remove filter <label>"`) is what both
 * clients' tests and the desktop's focus handling read.
 */
export function FilterChips(props: FilterChipsProps): JSX.Element {
  return (
    <span class={`flex min-w-0 flex-wrap items-center gap-1.5 ${props.class ?? ""}`}>
      <For each={props.filter().clauses}>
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
              {...props.removeAttrs}
              disabled={props.disabled?.() ?? false}
              aria-label={`Remove filter ${clauseLabel(clause)}`}
              onClick={() => props.onRemove(i())}
              class={`rounded px-0.5 opacity-70 hover:opacity-100 ${props.removeClass ?? ""}`}
            >
              ×
            </button>
          </span>
        )}
      </For>
    </span>
  );
}
