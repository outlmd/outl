import { For, Show, type JSX } from "solid-js";

/**
 * The small controls every Settings pane is built from. One owner, so a
 * toggle or a segmented control looks and behaves the same in every pane.
 * Palette tokens only (invariant 13); inner surfaces use `fg` alphas,
 * because `bg_elev` is the elevation colour of the window itself.
 */

/** Text field / select look, shared by every pane. */
export const FIELD_CLASS =
  "rounded-md border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2.5 py-1.5 text-chrome outline-none focus:border-(--color-selected)";

/** Extra classes for a field that wears a {@link FieldCaret}: no OS chevron, room for ours. */
export const CARET_FIELD_CLASS =
  "appearance-none pr-8 [&::-webkit-calendar-picker-indicator]:opacity-0 [&::-webkit-calendar-picker-indicator]:absolute [&::-webkit-calendar-picker-indicator]:inset-0";

/** Wraps a `<select>` or a datalist input and paints the one caret every dropdown-looking field shares. */
export function CaretField(props: { children: JSX.Element; class?: string }): JSX.Element {
  return (
    <div class={`relative inline-block ${props.class ?? ""}`}>
      {props.children}
      <svg
        aria-hidden="true"
        viewBox="0 0 12 12"
        class="pointer-events-none absolute right-2.5 top-1/2 h-3 w-3 -translate-y-1/2 text-(--color-outl-fg-dim)"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      >
        <path d="M3 4.5 6 7.5 9 4.5" />
      </svg>
    </div>
  );
}

/** A secondary button inside a pane (Switch…, Import notes…). */
export const PANE_BUTTON_CLASS =
  "shrink-0 rounded-md bg-(--color-outl-fg)/15 px-3 py-1.5 text-chrome-secondary font-medium hover:bg-(--color-outl-fg)/20 active:bg-(--color-outl-fg)/25";

/** A rounded group of rows. Rows separate with a hairline. */
export function SettingsCard(props: { children: JSX.Element }): JSX.Element {
  return (
    <div class="mb-4 divide-y divide-(--color-outl-fg)/10 rounded-lg border border-(--color-outl-fg)/10 bg-(--color-outl-fg)/[0.03]">
      {props.children}
    </div>
  );
}

/**
 * Title + hint on the left, the control on the right. `stacked` puts the
 * control under the text, for inputs that want the card's full width.
 */
export function SettingsRow(props: {
  title: string;
  hint?: JSX.Element;
  stacked?: boolean;
  /** Associates the title with a control (`<label for>`). */
  for?: string;
  children?: JSX.Element;
}): JSX.Element {
  return (
    <div
      class={
        props.stacked
          ? "space-y-3 px-4 py-3"
          : "flex items-center justify-between gap-6 px-4 py-3"
      }
    >
      <div class="min-w-0">
        <label for={props.for} class="block text-sm font-medium">
          {props.title}
        </label>
        <Show when={props.hint}>
          <div class="mt-0.5 text-chrome leading-relaxed text-(--color-outl-fg-dim)">
            {props.hint}
          </div>
        </Show>
      </div>
      <Show when={props.children}>
        <div class={props.stacked ? "" : "shrink-0"}>{props.children}</div>
      </Show>
    </div>
  );
}

/**
 * An on/off switch. `role="switch"` + `aria-checked` so a screen reader
 * says "on" / "off", and the track paints `--color-selected` when on
 * (DESIGN.md: a toggle that is on paints the selection colour).
 */
export function Toggle(props: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  disabled?: boolean;
  id?: string;
}): JSX.Element {
  return (
    <button
      type="button"
      role="switch"
      id={props.id}
      aria-checked={props.checked}
      aria-label={props.label}
      disabled={props.disabled}
      onClick={() => props.onChange(!props.checked)}
      class="relative h-5 w-9 shrink-0 rounded-full transition-colors disabled:opacity-50"
      classList={{
        "bg-(--color-selected)": props.checked,
        "bg-(--color-outl-fg)/20": !props.checked,
      }}
    >
      <span
        class="absolute top-0.5 h-4 w-4 rounded-full shadow transition-[left]"
        classList={{
          "left-[18px] bg-(--color-selected-fg)": props.checked,
          "left-0.5 bg-(--color-outl-fg)/70": !props.checked,
        }}
      />
    </button>
  );
}

/** One-of-N buttons in a pill. `aria-pressed` buttons inside a labelled group. */
export function Segmented<T extends string>(props: {
  value: T;
  options: ReadonlyArray<{ value: T; label: string }>;
  onChange: (next: T) => void;
  label: string;
}): JSX.Element {
  return (
    <div
      role="group"
      aria-label={props.label}
      class="inline-flex rounded-md border border-(--color-outl-fg)/10 bg-(--color-outl-fg)/5 p-0.5"
    >
      <For each={props.options}>
        {(o) => (
          <button
            type="button"
            aria-pressed={props.value === o.value}
            onClick={() => props.onChange(o.value)}
            class="rounded px-3 py-1 text-chrome-secondary font-medium"
            classList={{
              "bg-(--color-selected)/25 text-(--color-outl-fg)": props.value === o.value,
              "text-(--color-outl-fg-dim) hover:text-(--color-outl-fg)": props.value !== o.value,
            }}
          >
            {o.label}
          </button>
        )}
      </For>
    </div>
  );
}
