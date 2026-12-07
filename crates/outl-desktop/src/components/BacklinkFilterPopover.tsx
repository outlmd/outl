import { For, Show, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";

import { backlinkFacets } from "@outl/shared/api/backlinks";
import {
  pageClause,
  sameTarget,
  toggleClause,
} from "@outl/shared/backlink-filter";
import { PageGlyph } from "@outl/shared/icons";
import { createBacklinksKey } from "@outl/shared/namespace";
import { matchesQuery, searchQuery } from "@outl/shared/search";

import type { BacklinkFacet } from "@outl/shared/api/backlinks";

import { backlinksFilter, changeBacklinksFilter } from "../lib/backlinks-filter";
import { POPUP_SHELL_CLASS } from "../lib/chrome-classes";
import { rovingKeydown } from "../lib/keyboard-reach";
import { appState, setAppState } from "../lib/store";

const ROW = "[data-facet-row]";

/** Which polarity the filter holds for a facet, if any. */
function stateOf(f: BacklinkFacet): "off" | "on" | "exclude" {
  const target = pageClause(f, false).facet;
  const hit = backlinksFilter().clauses.find((c) => sameTarget(c.facet, target));
  if (!hit) return "off";
  return hit.exclude ? "exclude" : "on";
}

/**
 * The filter popover: a search box that adds a text clause, and the
 * candidate pages with their counts.
 *
 * Mounted only while open, and it asks `backlink_facets` **once, on
 * mount** (invariant 15: the candidate list is a column behind a closed
 * panel until someone opens it). The fetch has its own "Loading pages…"
 * placeholder and never touches page state (`UX.md` → Never block a
 * keystroke). The counts are those of the unfiltered references, so they
 * do not move as the user clicks; staleness while open is accepted.
 *
 * Clicking a row includes, shift-click excludes; in the box, Enter adds
 * a text include and Shift+Enter a text exclude. Every click builds on
 * `backlinksFilter()`, which is optimistic, so a second quick click sees
 * the first.
 *
 * **The popover owns the keyboard**, as `<FindBar />` does: every key is
 * `stopPropagation`ed so the window dispatcher never reads `j` typed in
 * the box as a Normal-mode motion. Its open state is component-local and
 * deliberately **not** an `appState.*Open` flag, which `find-session.ts`
 * would count as a modal.
 */
export function BacklinkFilterPopover(props: {
  /** `restoreFocus` is true for Escape, so the keyboard lands back on the button. */
  onClose: (restoreFocus: boolean) => void;
}) {
  const [facets, setFacets] = createSignal<BacklinkFacet[] | null>(null);
  const [typed, setTyped] = createSignal("");
  let root!: HTMLDivElement;
  let input!: HTMLInputElement;
  let alive = true;

  onMount(() => {
    input.focus();
    const slug = appState.page?.slug;
    if (!slug) {
      setFacets([]);
      return;
    }
    backlinkFacets(slug)
      .then((r) => alive && setFacets(r))
      .catch((e) => {
        if (!alive) return;
        setAppState("lastError", e instanceof Error ? e.message : String(e));
        setFacets([]);
      });
  });

  // A navigation closes it: the candidates belong to the page it opened on.
  const pageKey = createBacklinksKey(() => appState.page);
  createEffect(on(pageKey, () => props.onClose(false), { defer: true }));

  const outside = (e: MouseEvent) => {
    const anchor = root.parentElement;
    if (anchor && !anchor.contains(e.target as Node)) props.onClose(false);
  };
  document.addEventListener("mousedown", outside);
  onCleanup(() => {
    alive = false;
    document.removeEventListener("mousedown", outside);
  });

  const shown = () => {
    const all = facets() ?? [];
    const q = searchQuery(typed());
    return q === null ? all : all.filter((f) => matchesQuery(q, [f.label]));
  };

  function addText(exclude: boolean) {
    const query = typed().trim();
    if (query === "") return;
    changeBacklinksFilter(
      toggleClause(backlinksFilter(), { facet: { kind: "text", query }, exclude }),
    );
    setTyped("");
  }

  function pick(f: BacklinkFacet, exclude: boolean) {
    changeBacklinksFilter(toggleClause(backlinksFilter(), pageClause(f, exclude)));
  }

  function onInputKey(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      addText(e.shiftKey);
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      root.querySelector<HTMLElement>(ROW)?.focus();
    }
  }

  return (
    <div
      ref={root}
      role="dialog"
      aria-label="Filter backlinks"
      data-backlink-filter-popover
      class={`absolute top-full right-0 z-30 mt-1 w-72 ${POPUP_SHELL_CLASS}`}
      onKeyDown={(e) => {
        // Every key, so the dispatcher never sees what is typed here.
        e.stopPropagation();
        if (e.key === "Escape") {
          e.preventDefault();
          props.onClose(true);
        }
      }}
    >
      <input
        ref={input}
        type="search"
        value={typed()}
        placeholder="Filter by page or text"
        aria-label="Filter by page or text"
        onInput={(e) => setTyped(e.currentTarget.value)}
        onKeyDown={onInputKey}
        class="mb-1 w-full rounded-md border border-(--color-outl-border)/60 bg-transparent px-2 py-1 text-chrome outline-none"
      />
      <Show
        when={facets() !== null}
        fallback={<p class="px-2 py-1.5 text-chrome-secondary opacity-60">Loading pages…</p>}
      >
        <ul role="list" onKeyDown={(e) => rovingKeydown(e, "vertical", { items: ROW })}>
          <For each={shown()}>
            {(f) => (
              <li>
                <button
                  type="button"
                  data-facet-row
                  aria-pressed={stateOf(f) !== "off"}
                  onClick={(e) => pick(f, e.shiftKey)}
                  onKeyDown={(e) => {
                    if (e.key !== "Enter") return;
                    e.preventDefault();
                    pick(f, e.shiftKey);
                  }}
                  class={`flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left ${
                    stateOf(f) === "on"
                      ? "bg-selected/20"
                      : stateOf(f) === "exclude"
                        ? "border border-(--color-outl-border)"
                        : "opacity-80 hover:opacity-100"
                  }`}
                >
                  <PageGlyph kind={f.is_journal ? "journal" : "page"} class="self-center" />
                  <span class="min-w-0 flex-1 truncate">
                    {stateOf(f) === "exclude" ? "not " : ""}
                    {f.label}
                  </span>
                  <span class="text-chrome-secondary opacity-60">{f.count}</span>
                </button>
              </li>
            )}
          </For>
        </ul>
        <Show when={shown().length === 0}>
          <p class="px-2 py-1.5 text-chrome-secondary opacity-60">
            No pages match. Enter adds the words as a text filter.
          </p>
        </Show>
      </Show>
    </div>
  );
}
