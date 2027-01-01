/**
 * The grouped-list vocabulary of the Settings screen: the pieces an iOS
 * Settings page is made of, drawn once so every row on every page agrees.
 *
 * Presentational on purpose. A row owns its tap target and its semantics
 * (`role="switch"`, `role="radio"`), never what the tap does: the screen
 * decides that, and fires the haptic, because the rule differs by row
 * (light on a switch, selection on a picker, none on plain navigation).
 *
 * **Never name a local component `Switch`, `For`, `Show`, `Match`,
 * `Index`, `Dynamic`, `Portal`, `Suspense` or `ErrorBoundary`.**
 * `babel-preset-solid` auto-imports the built-in for that tag name even
 * when the module declares its own, and a childless `<Switch>` throws
 * inside Solid's memo: the toggle was once called `Switch` and the gear
 * opened nothing at all. That is why the row below is `SwitchRow` and the
 * knob `IosToggle`.
 *
 * Props are read through the getter, never destructured: the screen is
 * mounted once and these rows repaint as its signals change.
 */

import { For, Show, type JSX } from "solid-js";

/** Hairline separators start at the label, not the card's edge, like UIKit's
 *  inset grouped table: the first row of a group has none. */
const ROW = "group/row flex w-full items-stretch pl-4 text-left active:bg-(--color-outl-border)/30";
const ROW_BODY =
  "flex min-h-11 min-w-0 flex-1 items-center gap-3 border-t border-(--color-outl-border)/40 py-2 pr-4 group-first/row:border-t-0";
const LABEL = "min-w-0 flex-1 text-body text-(--color-outl-fg)";

/** iOS segmented control: one of a few short choices, each a toggle button. */
export function SegmentedControl<T extends string>(props: {
  label: string;
  options: readonly { value: T; label: string }[];
  value: T;
  onSelect: (value: T) => void;
}): JSX.Element {
  return (
    <div
      role="group"
      aria-label={props.label}
      class="mx-4 mb-4 flex gap-0.5 rounded-xl bg-(--color-outl-border)/40 p-0.5"
    >
      <For each={props.options}>
        {(option) => (
          <button
            type="button"
            aria-pressed={props.value === option.value}
            onClick={() => props.onSelect(option.value)}
            class="min-h-11 min-w-0 flex-1 rounded-[10px] px-2 text-subheadline text-(--color-outl-fg)"
            classList={{
              "bg-(--color-outl-bg-elev) font-semibold shadow-sm": props.value === option.value,
            }}
          >
            {option.label}
          </button>
        )}
      </For>
    </div>
  );
}

/** A titled card of rows, with an optional footer in the same breath. */
export function InsetGroup(props: {
  header?: string;
  footer?: JSX.Element;
  /** Names the card as one choice group when it holds `CheckRow`s. */
  radiogroup?: string;
  children: JSX.Element;
}): JSX.Element {
  return (
    <section class="mb-6" aria-label={props.header}>
      <Show when={props.header}>
        <GroupHeader>{props.header}</GroupHeader>
      </Show>
      <div
        class="mx-4 overflow-hidden rounded-xl bg-(--color-outl-bg-elev)"
        role={props.radiogroup ? "radiogroup" : undefined}
        aria-label={props.radiogroup}
      >
        {props.children}
      </div>
      <Show when={props.footer}>
        <GroupFooter>{props.footer}</GroupFooter>
      </Show>
    </section>
  );
}

/** The small caps title above a group. */
export function GroupHeader(props: { children: JSX.Element }): JSX.Element {
  return (
    <h2 class="px-8 pb-1.5 text-footnote font-semibold uppercase tracking-wide text-(--color-outl-fg-dim)">
      {props.children}
    </h2>
  );
}

/** The short sentence under a group. */
export function GroupFooter(props: { children: JSX.Element }): JSX.Element {
  return (
    <p class="px-8 pt-1.5 text-caption1 leading-snug text-(--color-outl-fg-dim)">
      {props.children}
    </p>
  );
}

export function ChevronRight(): JSX.Element {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      width="14"
      height="14"
      fill="none"
      stroke="currentColor"
      stroke-width="2.5"
      stroke-linecap="round"
      stroke-linejoin="round"
      class="shrink-0 text-(--color-outl-fg-dimmer)"
    >
      <path d="m9 6 6 6-6 6" />
    </svg>
  );
}

function ChevronLeft(): JSX.Element {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      width="20"
      height="20"
      fill="none"
      stroke="currentColor"
      stroke-width="2.5"
      stroke-linecap="round"
      stroke-linejoin="round"
    >
      <path d="m15 6-6 6 6 6" />
    </svg>
  );
}

function Checkmark(): JSX.Element {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      width="18"
      height="18"
      fill="none"
      stroke="currentColor"
      stroke-width="2.5"
      stroke-linecap="round"
      stroke-linejoin="round"
      class="shrink-0 text-(--color-outl-accent)"
    >
      <path d="m5 12.5 4.5 4.5L19 7.5" />
    </svg>
  );
}

/** A row that goes somewhere: label left, an optional value, a chevron. */
export function NavRow(props: {
  label: JSX.Element;
  /** What the destination currently holds. Omitted while it is unknown. */
  value?: JSX.Element;
  onClick: () => void;
}): JSX.Element {
  return (
    <button type="button" class={ROW} onClick={() => props.onClick()}>
      <span class={ROW_BODY}>
        <span class={LABEL}>{props.label}</span>
        <Show when={props.value}>
          <span class="flex min-w-0 shrink items-center gap-1.5 truncate text-body text-(--color-outl-fg-dim)">
            {props.value}
          </span>
        </Show>
        <ChevronRight />
      </span>
    </button>
  );
}

/** A row that does something rather than going somewhere. */
export function ActionRow(props: {
  label: JSX.Element;
  onClick: () => void;
  /** Red, for an action that throws something away. */
  destructive?: boolean;
}): JSX.Element {
  return (
    <button type="button" class={ROW} onClick={() => props.onClick()}>
      <span class={ROW_BODY}>
        <span
          class={`min-w-0 flex-1 text-body ${
            props.destructive ? "text-(--color-outl-destructive)" : "text-(--color-outl-accent)"
          }`}
        >
          {props.label}
        </span>
      </span>
    </button>
  );
}

/** One choice out of a list: the checkmark marks the one in force. */
export function CheckRow(props: {
  label: JSX.Element;
  /** A second, quieter line (a literal, so it may be monospace). */
  detail?: JSX.Element;
  checked: boolean;
  onSelect: () => void;
}): JSX.Element {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={props.checked}
      class={ROW}
      onClick={() => props.onSelect()}
    >
      <span class={ROW_BODY}>
        <span class="flex min-w-0 flex-1 flex-col">
          <span class="text-body text-(--color-outl-fg)">{props.label}</span>
          <Show when={props.detail}>
            <span class="font-mono text-footnote text-(--color-outl-fg-dim)">{props.detail}</span>
          </Show>
        </span>
        <span class="flex w-[18px] shrink-0 justify-end">
          <Show when={props.checked}>
            <Checkmark />
          </Show>
        </span>
      </span>
    </button>
  );
}

/** iOS-style switch. Presentational: the enclosing row owns the tap and
 *  the `role="switch"` semantics, so this is `aria-hidden` and never a
 *  second focus stop for the same control. */
export function IosToggle(props: { on: boolean }): JSX.Element {
  return (
    <span
      aria-hidden="true"
      class="relative block h-[31px] w-[51px] shrink-0 rounded-full transition-colors duration-200"
      classList={{
        "bg-(--color-outl-accent)": props.on,
        "bg-(--color-outl-border)": !props.on,
      }}
    >
      <span
        class="absolute top-[2px] block h-[27px] w-[27px] rounded-full bg-white shadow-[0_1px_3px_rgba(0,0,0,0.3)] transition-[left] duration-200"
        style={{ left: props.on ? "22px" : "2px" }}
      />
    </span>
  );
}

/** A row with a switch: owns the `role="switch"` semantics `IosToggle` defers to. */
export function SwitchRow(props: {
  on: boolean;
  onToggle: () => void;
  label: JSX.Element;
  disabled?: boolean;
  ariaLabel?: string;
}): JSX.Element {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={props.on}
      aria-label={props.ariaLabel}
      disabled={props.disabled}
      onClick={() => props.onToggle()}
      class={`${ROW} disabled:opacity-50`}
    >
      <span class={ROW_BODY}>
        <span class={LABEL}>{props.label}</span>
        <IosToggle on={props.on} />
      </span>
    </button>
  );
}

/** "Done": the one way out of the screen, from the root or from any page. */
export function DoneButton(props: { onClick: () => void }): JSX.Element {
  return (
    <button
      type="button"
      onClick={() => props.onClick()}
      class="flex min-h-11 min-w-11 items-center justify-end px-2 text-body font-semibold text-(--color-outl-accent) active:opacity-50"
    >
      Done
    </button>
  );
}

/** The bar of a pushed page: Back to the page it came from, the page's own
 *  title in the middle, Done on the right. */
export function SubpageHeader(props: {
  title: string;
  backLabel: string;
  onBack: () => void;
  onDone: () => void;
}): JSX.Element {
  return (
    <div class="grid grid-cols-[1fr_auto_1fr] items-center">
      <button
        type="button"
        aria-label="Back"
        onClick={() => props.onBack()}
        class="flex min-h-11 items-center gap-0.5 justify-self-start text-body text-(--color-outl-accent) active:opacity-50"
      >
        <ChevronLeft />
        {props.backLabel}
      </button>
      <h1 class="truncate text-body font-semibold text-(--color-outl-fg)">{props.title}</h1>
      <span class="justify-self-end">
        <DoneButton onClick={props.onDone} />
      </span>
    </div>
  );
}
