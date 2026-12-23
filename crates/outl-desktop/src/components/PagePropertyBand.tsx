import { For, Show, createEffect, createMemo, createSignal, on, type JSX } from "solid-js";

import type { InlineToken } from "@outl/shared/api/types";
import {
  PropertyValue,
  propertyChips,
  propertyRefTokens,
} from "@outl/shared/markdown";

import {
  pagePropertyBand,
  pagePropertySummary,
  type BandPreference,
} from "../lib/page-property-band";
import { PagePropertyRow } from "./PagePropertyRow";
import { PropertyEditor } from "./PropertyEditor";

/**
 * The page's `key:: value` properties under the title.
 *
 * Collapsed (the default) it is **one line** — the values first, the
 * key receding into the tooltip, the rest as `+N more` — so a page with
 * a dozen properties does not push its outline down. Expanded it is the
 * stacked form: one property per row, with the editor's own add / edit /
 * delete.
 *
 * Opening and closing is a view preference on this device
 * (`lib/page-property-band.ts`); it never calls `onCommit`, and nothing
 * about it reaches the `.md`.
 */
export function PagePropertyBand(props: {
  properties?: ReadonlyArray<readonly [string, string]>;
  pageTitle: string;
  onCommit: (key: string, value: string) => void | Promise<void>;
  onError?: (message: string) => void;
  chipClass?: string;
  inputClass?: string;
  /** `page_property_tokens`, keyed by value. */
  tokens?: Record<string, InlineToken[]>;
  onRefClick?: (target: string) => void;
  /** Injected for tests; the window's own preference by default. */
  preference?: BandPreference;
}): JSX.Element {
  const pref = () => props.preference ?? pagePropertyBand();
  const visible = createMemo(() => propertyChips(props.properties));
  const summary = createMemo(() => pagePropertySummary(props.properties, props.pageTitle));
  /** Keys whose row is showing `less`. Held here because the rows are
   *  rebuilt on every re-apply of the page (see `PagePropertyRow`). */
  const [openRows, setOpenRows] = createSignal<ReadonlySet<string>>(new Set());
  /** A fresh object per page. `PageHeader` keeps the band mounted across
   *  navigation, so without a key the editor — and an add row typed on
   *  the last page, which Enter would write to this one — survived it.
   *  The keyed `<Show>`'s child takes a parameter on purpose: Solid
   *  renders a zero-parameter child once, never per value. */
  const pageKey = createMemo(() => ({ title: props.pageTitle }));
  createEffect(on(pageKey, () => setOpenRows(new Set<string>()), { defer: true }));
  /** The page the add row was opened for. Recorded rather than a bare
   *  flag because the keyed remount runs before any effect could clear
   *  one: the next page's editor would read `true` and reopen it. */
  const [addOpenFor, setAddOpenFor] = createSignal<object | null>(null);
  const addOpen = () => addOpenFor() === pageKey();
  const setAddOpen = (open: boolean) => setAddOpenFor(open ? pageKey() : null);
  const toggleRow = (key: string) =>
    setOpenRows((prev) => {
      const next = new Set(prev);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  const editor = (stacked: boolean) => (
    <PropertyEditor
      properties={props.properties}
      noun="page property"
      addAffordance="always"
      onCommit={props.onCommit}
      onError={props.onError}
      chipClass={props.chipClass}
      inputClass={props.inputClass}
      tokens={props.tokens}
      onRefClick={props.onRefClick}
      addOpen={addOpen()}
      onAddOpenChange={setAddOpen}
      layout={stacked ? "stacked" : "row"}
      renderChip={
        stacked
          ? (chip, ctl) => (
              <PagePropertyRow
                chip={chip}
                open={openRows().has(chip.key)}
                onToggle={() => toggleRow(chip.key)}
                edit={ctl.edit}
                remove={ctl.remove}
                tokens={propertyRefTokens(props.tokens, chip.value)}
                onRefClick={props.onRefClick}
              />
            )
          : undefined
      }
    />
  );

  let summaryToggle: HTMLButtonElement | undefined;
  let hideToggle: HTMLButtonElement | undefined;

  /** Open or close the form. The toggle that was pressed unmounts, so
   *  when it held focus the caret moves to its replacement; dropped on
   *  `<body>`, the next arrow would leave the header's group and move
   *  the outline selection. The microtask lets the `<Show>` swap first,
   *  as `PageTitleEditor`'s `restoreFocus` does. A mouse click never
   *  leaves focus here (`releasePointerFocus`), so only the keyboard
   *  path moves it. Closing also closes an add row left open, which is
   *  what Esc on it does. */
  const setExpanded = (open: boolean, e: { currentTarget: HTMLElement }) => {
    const hadFocus = e.currentTarget.contains(document.activeElement);
    if (!open) setAddOpen(false);
    pref().set(open);
    if (hadFocus) queueMicrotask(() => (open ? hideToggle : summaryToggle)?.focus());
  };

  /** WebKitGTK and WebView2 focus a button on click; WKWebView does not.
   *  Left there, focus outlives the click while `j` / `k` move the
   *  outline selection, and the next Enter — meant as "edit the selected
   *  block" — would be taken by `keepActivationKeys` as the button's own.
   *  Released on `mouseup`, before `click`, so every runtime behaves like
   *  macOS: a pointer acts, the keyboard keeps its place. */
  const releasePointerFocus = (e: MouseEvent) => {
    const active = document.activeElement;
    if (
      active instanceof HTMLButtonElement &&
      e.currentTarget instanceof HTMLElement &&
      e.currentTarget.contains(active) &&
      e.target instanceof Node &&
      active.contains(e.target)
    ) {
      active.blur();
    }
  };

  /** Enter / Space on one of the band's buttons is the button's own
   *  activation. The band sits inside the outline region, so without
   *  this the Normal-mode dispatcher reads the key as a chord, prevents
   *  the click and edits the selected block instead. Propagation only:
   *  the native activation still runs. */
  const keepActivationKeys = (e: KeyboardEvent) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    if (e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return;
    if (!(e.target instanceof HTMLButtonElement)) return;
    e.stopPropagation();
  };

  /** The ref tokens of a summary item, when the line prints its value as
   *  written (a `tags` item prints a count instead). */
  const itemTokens = (item: { key: string; label: string }) => {
    const value = visible().find((c) => c.key === item.key)?.value;
    if (!props.onRefClick || value !== item.label) return undefined;
    return propertyRefTokens(props.tokens, value);
  };
  const linkedSummary = () => summary().items.some((i) => itemTokens(i));

  const describe = () => {
    const s = summary();
    if (s.items.length === 0) {
      const n = visible().length;
      return `${n} ${n === 1 ? "property" : "properties"}`;
    }
    return s.items.map((i) => `${i.key}: ${i.label}`).join(", ") +
      (s.overflow > 0 ? `, ${s.overflow} more` : "");
  };

  const SummaryLine = () => (
    <Show
      when={summary().items.length > 0}
      fallback={<span class="text-(--color-outl-fg-dim)">{describe()}</span>}
    >
      <For each={summary().items}>
        {(item, i) => (
          <>
            <Show when={i() > 0}>
              <span class="text-(--color-outl-border)" aria-hidden="true">
                ·
              </span>
            </Show>
            <span
              class={`min-w-0 truncate text-(--color-outl-fg-dim) ${
                item.key.toLowerCase() === "url" ? "font-mono" : ""
              }`}
              title={item.key}
            >
              <PropertyValue
                value={item.label}
                tokens={itemTokens(item)}
                onRefClick={props.onRefClick}
              />
            </span>
          </>
        )}
      </For>
      <Show when={summary().overflow > 0}>
        <span class="text-(--color-outl-border)" aria-hidden="true">
          ·
        </span>
        <span class="shrink-0 text-(--color-outl-fg-dimmer)">
          +{summary().overflow} more
        </span>
      </Show>
    </Show>
  );

  return (
    <div
      class="outl-focus-hide"
      data-page-property-band
      onKeyDown={keepActivationKeys}
      onMouseUp={releasePointerFocus}
    >
      <Show when={pageKey()} keyed>
        {(_page) => (
          <Show when={visible().length > 0} fallback={editor(false)}>
            <Show
              when={pref().expanded()}
              fallback={
                <div class="mt-1 flex items-center gap-2 text-chrome leading-[1.35]">
                  <Show
                    when={linkedSummary()}
                    fallback={
                      <button
                        ref={summaryToggle}
                        type="button"
                        data-outl-header-stop
                        data-page-property-summary
                        aria-expanded="false"
                        aria-label={`Page properties: ${describe()}. Show all`}
                        title="Show all page properties"
                        class="flex min-w-0 items-center gap-1.5 overflow-hidden whitespace-nowrap text-left"
                        onClick={(e) => setExpanded(true, e)}
                      >
                        <SummaryLine />
                      </button>
                    }
                  >
                    {/* Refs are buttons, so the line is not one: the
                        chevron is the toggle and its click lands here. */}
                    <span
                      class="flex min-w-0 items-center gap-1.5 overflow-hidden whitespace-nowrap"
                      data-property-edit
                      onClick={(e) => setExpanded(true, e)}
                    >
                      <button
                        ref={summaryToggle}
                        type="button"
                        data-outl-header-stop
                        data-page-property-summary
                        aria-expanded="false"
                        aria-label={`Page properties: ${describe()}. Show all`}
                        title="Show all page properties"
                        class="shrink-0 text-(--color-outl-fg-dimmer)"
                      >
                        ▸
                      </button>
                      <SummaryLine />
                    </span>
                  </Show>
                  <button
                    type="button"
                    class="shrink-0 rounded px-1.5 py-0.5 text-chrome-secondary leading-none opacity-40 active:bg-(--color-outl-fg)/10 hover:opacity-100 focus:opacity-100"
                    aria-label="Add page property"
                    title="Add a page property"
                    onClick={() => {
                      pref().set(true);
                      setAddOpen(true);
                    }}
                  >
                    + prop
                  </button>
                </div>
              }
            >
              <div class="mt-1">
                <button
                  ref={hideToggle}
                  type="button"
                  data-outl-header-stop
                  aria-expanded="true"
                  aria-label="Hide page properties"
                  title="Hide page properties"
                  class="text-chrome leading-[1.35] text-(--color-outl-fg-dimmer) hover:text-(--color-outl-fg)"
                  onClick={(e) => setExpanded(false, e)}
                >
                  Properties ▾
                </button>
                {editor(true)}
              </div>
            </Show>
          </Show>
        )}
      </Show>
    </div>
  );
}
