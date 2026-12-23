import { Show, type JSX } from "solid-js";

import type { InlineToken } from "@outl/shared/api/types";
import { PropertyValue, type PropertyChip } from "@outl/shared/markdown";

import { propertyHint, splitTags } from "../lib/page-property-band";

/** A value longer than this gets a `more` control. Fixed, not measured:
 *  the answer has to be the same in a test with no layout. */
export const LONG_VALUE_CHARS = 80;
/** Tags shown before the `+N`. */
export const VISIBLE_TAGS = 3;

/**
 * One row of the expanded page property form: the key in a fixed column,
 * the value (click to edit), `more` / `less` when it is long, and `×`.
 *
 * Display hints only — `tags` splits on commas and spaces, `url` is
 * mono, a truthy `draft` is heavier. The value written back is always
 * the original string, because editing goes through `PropertyEditor`'s
 * own input.
 *
 * `open` (more / less) is owned by the band, not by this row:
 * `PropertyEditor`'s `<For>` rebuilds every row whenever the page's
 * properties are re-applied, which happens after every block commit, so
 * a row-local signal snapped back to `more` on an unrelated edit.
 */
export function PagePropertyRow(props: {
  chip: PropertyChip;
  open: boolean;
  onToggle: () => void;
  edit: () => void;
  remove: () => void;
  /** Set only when the value holds a ref. */
  tokens?: InlineToken[];
  onRefClick?: (target: string) => void;
}): JSX.Element {
  const linked = () => (props.onRefClick ? props.tokens : undefined);
  const open = () => props.open;
  const hint = () => propertyHint(props.chip.key, props.chip.value);
  const tags = () => (hint() === "tags" ? splitTags(props.chip.value) : []);
  const isLong = () =>
    props.chip.value.length > LONG_VALUE_CHARS ||
    (hint() === "tags" && tags().length > VISIBLE_TAGS);

  const valueText = (): string => {
    if (hint() !== "tags") return props.chip.value;
    const all = tags();
    if (open() || all.length <= VISIBLE_TAGS) return all.join(", ");
    return `${all.slice(0, VISIBLE_TAGS).join(", ")} +${all.length - VISIBLE_TAGS}`;
  };

  const valueClass = () =>
    [
      "min-w-0 text-left",
      open() ? "whitespace-normal break-words" : "truncate",
      hint() === "url" ? "font-mono" : "",
      hint() === "draft"
        ? "font-medium text-(--color-outl-fg)"
        : "text-(--color-outl-fg-dim)",
    ].join(" ");

  const MoreToggle = () => (
    <Show when={isLong()}>
      <button
        type="button"
        class="shrink-0 rounded px-1 text-(--color-outl-fg-dimmer) hover:text-(--color-outl-fg)"
        aria-expanded={open()}
        aria-label={`${open() ? "Show less" : "Show more"} of ${props.chip.key}`}
        onClick={(e) => {
          e.stopPropagation();
          props.onToggle();
        }}
      >
        {open() ? "less" : "more"}
      </button>
    </Show>
  );

  return (
    <div
      class="grid grid-cols-[7rem_minmax(0,1fr)_auto] items-baseline gap-x-2 text-chrome leading-[1.35]"
      data-property-row={props.chip.key}
    >
      <Show
        when={linked()}
        fallback={
          <>
            <span class="truncate text-(--color-outl-fg-dimmer)" title={props.chip.key}>
              {props.chip.key}
            </span>
            <span class="flex min-w-0 items-baseline gap-1.5">
              <button
                type="button"
                class={valueClass()}
                title={`${props.chip.key}:: ${props.chip.value}`}
                onClick={props.edit}
              >
                {valueText()}
              </button>
              <MoreToggle />
            </span>
          </>
        }
      >
        {(tokens) => (
          // A ref is a button of its own, so the value is not one: the key
          // is the edit button, and its click reaches this wrapper.
          <span class="contents" data-property-edit onClick={props.edit}>
            <button
              type="button"
              class="truncate text-left text-(--color-outl-fg-dimmer)"
              title={props.chip.key}
              aria-label={`Edit page property ${props.chip.key}`}
            >
              {props.chip.key}
            </button>
            <span class="flex min-w-0 items-baseline gap-1.5">
              <span
                class={valueClass()}
                title={`${props.chip.key}:: ${props.chip.value}`}
              >
                <PropertyValue
                  value={props.chip.value}
                  tokens={tokens()}
                  onRefClick={props.onRefClick}
                />
              </span>
              <MoreToggle />
            </span>
          </span>
        )}
      </Show>
      <button
        type="button"
        class="rounded px-1 text-chrome-secondary leading-none opacity-50 active:bg-(--color-outl-fg)/10 hover:opacity-100 focus:opacity-100"
        aria-label={`Delete page property ${props.chip.key}`}
        title={`Delete ${props.chip.key}::`}
        onClick={props.remove}
      >
        ×
      </button>
    </div>
  );
}

