import { Show, createSignal } from "solid-js";

import { backlinksCountOf } from "@outl/shared/backlink-filter";
import { FoldHeader } from "@outl/shared/section-fold";

import { toggleBacklinksOrder } from "../lib/backlinks-fetch";
import { toggleBacklinksFold } from "../lib/backlinks-fold";
import {
  backlinksFilterActive,
  backlinksTotal,
  filterSetInFlight,
} from "../lib/backlinks-filter";
import { backlinksHeaderKeydown } from "../lib/keyboard-reach";
import { appState } from "../lib/store";
import { BacklinkFilterChips } from "./BacklinkFilterChips";
import { BacklinkFilterPopover } from "./BacklinkFilterPopover";

/** `3 refs`, or `3 of 12 refs` while a filter narrows them. */
function countText(): string {
  const shown = appState.backlinks.length;
  const filtered = backlinksFilterActive();
  const count = backlinksCountOf(shown, backlinksTotal(), filtered);
  return `${count} ref${shown === 1 && !filtered ? "" : "s"}`;
}

/**
 * The Backlinks header: the fold toggle with its count (folded too), the
 * `loading…` mark, the filter chips, the filter button and the order
 * toggle.
 *
 * Its own keyboard region (`data-outl-region="backlinks"`) with an arrow
 * stop per control, because the outline's cursor does not reach it and a
 * control a mouse can hit has to be reachable without one
 * (`backlinksHeaderKeydown`). The region is a wrapper `<div>`:
 * `<FoldHeader />` takes no attributes for its own `<header>`.
 *
 * The mark is the section's own: the rows stay up while a refetch or a
 * filter set is in flight and nothing page-level loads
 * (`UX.md` → Never block a keystroke).
 */
export function BacklinksHeader() {
  const [open, setOpen] = createSignal(false);
  let filterButton!: HTMLButtonElement;

  return (
    <div data-outl-region="backlinks" onKeyDown={backlinksHeaderKeydown}>
      <FoldHeader
        section="backlinks"
        title="Backlinks"
        sizeClass="text-chrome-secondary"
        class="mt-3 mb-2"
        onToggle={toggleBacklinksFold}
        buttonAttrs={{ "data-backlinks-stop": "" }}
        count={<span class="whitespace-nowrap">{countText()}</span>}
      >
        <div class="flex min-w-0 items-baseline justify-end gap-2 text-chrome-secondary">
          <Show when={appState.backlinksLoading || filterSetInFlight()}>
            <span
              data-backlinks-pending
              class="animate-pulse font-normal opacity-70"
            >
              loading…
            </span>
          </Show>
          <BacklinkFilterChips />
          {/* The two buttons never wrap: when the chips grow they wrap
              among themselves, and the popover anchored to Filter stays
              where the pointer found it. */}
          <div
            data-backlinks-controls
            class="flex shrink-0 items-baseline gap-2 whitespace-nowrap"
          >
            <div class="relative">
              <button
                ref={filterButton}
                type="button"
                data-backlinks-filter-button
                data-backlinks-stop=""
                aria-haspopup="dialog"
                aria-expanded={open()}
                title="Filter backlinks"
                onClick={() => setOpen(!open())}
                class="flex items-center gap-1 rounded px-1.5 py-0.5 opacity-60 hover:opacity-100 active:bg-(--color-outl-fg)/5"
              >
                <span aria-hidden="true">⌕</span>
                <span>Filter</span>
              </button>
              <Show when={open()}>
                <BacklinkFilterPopover
                  onClose={(restoreFocus) => {
                    setOpen(false);
                    if (restoreFocus) filterButton.focus();
                  }}
                />
              </Show>
            </div>
            {/* Direction toggle (issue #142). The arrow tracks the order:
                ↓ newest-on-top, ↑ oldest-on-top. */}
            <button
              type="button"
              data-backlinks-stop=""
              onClick={() => void toggleBacklinksOrder()}
              title={
                appState.backlinksOrder === "newest"
                  ? "Newest first — click for oldest first"
                  : "Oldest first — click for newest first"
              }
              class="flex items-center gap-1 rounded px-1.5 py-0.5 opacity-60 hover:opacity-100 active:bg-(--color-outl-fg)/5"
            >
              <span aria-hidden="true">
                {appState.backlinksOrder === "newest" ? "↓" : "↑"}
              </span>
              <span>
                {appState.backlinksOrder === "newest" ? "Newest" : "Oldest"}
              </span>
            </button>
          </div>
        </div>
      </FoldHeader>
    </div>
  );
}
