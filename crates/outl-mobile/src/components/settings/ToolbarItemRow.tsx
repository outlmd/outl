/**
 * One button of the toolbar in the settings list. Every control is a
 * sibling 44px target; only the drag handle claims the touch gesture.
 * Move up / down are for screen readers and keyboards: hidden until
 * focused.
 */

import { Show, type JSX } from "solid-js";
import type { ToolbarEntry } from "@outl/shared/toolbar";

import { ToolbarGlyph } from "../ToolbarGlyph";
import { IosToggle } from "./ios-list";

const CONTROL =
  "flex min-h-11 min-w-11 shrink-0 items-center justify-center rounded-lg active:bg-(--color-outl-border)/30 disabled:opacity-30";

/** Reachable by name and by Tab, drawn only while focused. No `CONTROL`
 *  here: its 44px minimum would defeat `sr-only`. */
const MOVE =
  "sr-only shrink-0 items-center justify-center rounded-lg text-(--color-outl-accent) focus:not-sr-only focus:flex focus:min-h-11 focus:min-w-11 disabled:opacity-30";

export function ToolbarItemRow(props: {
  entry: ToolbarEntry;
  icon?: string;
  unavailable: boolean;
  first: boolean;
  last: boolean;
  dragging: boolean;
  /** A drag is in progress somewhere in the list. */
  sorting: boolean;
  /** Vertical offset while a drag is in progress. */
  offset: number;
  onDragStart: (e: PointerEvent & { currentTarget: HTMLButtonElement }) => void;
  onDragMove: (e: PointerEvent) => void;
  onDragEnd: (e: PointerEvent) => void;
  onDragCancel: (e: PointerEvent) => void;
  onMoveUp: () => void;
  onMoveDown: () => void;
  onToggle: () => void;
  onRemove: () => void;
}): JSX.Element {
  let up!: HTMLButtonElement;
  let down!: HTMLButtonElement;

  /** A move can re-insert the row or disable the button, and either drops
   *  focus. Put it back, on the other button at an end of the list. */
  function moveKeepingFocus(button: HTMLButtonElement, move: () => void) {
    const focused = document.activeElement === button;
    move();
    if (!focused) return;
    const other = button === up ? down : up;
    (button.disabled ? other : button).focus();
  }

  return (
    <div
      data-toolbar-row={props.entry.id}
      class="flex items-center border-t border-(--color-outl-border)/40 bg-(--color-outl-bg-elev) pl-1 pr-2 first:border-t-0"
      classList={{
        "relative z-10 shadow-[var(--shadow-capsule)]": props.dragging,
        "motion-safe:transition-transform": props.sorting && !props.dragging,
      }}
      style={{ transform: props.offset ? `translateY(${props.offset}px)` : undefined }}
    >
      <button
        type="button"
        aria-label={`Drag ${props.entry.label}`}
        class={`${CONTROL} text-(--color-outl-fg-dimmer)`}
        style={{ "touch-action": "none" }}
        onPointerDown={(e) => props.onDragStart(e)}
        onPointerMove={(e) => props.onDragMove(e)}
        onPointerUp={(e) => props.onDragEnd(e)}
        onPointerCancel={(e) => props.onDragCancel(e)}
        on:lostpointercapture={(e) => props.onDragCancel(e)}
      >
        <Icon path="M5 8h14M5 12h14M5 16h14" />
      </button>

      <div class="flex min-w-0 flex-1 flex-wrap items-center justify-end py-1">
        <div
          class="flex min-w-28 flex-1 items-center gap-2 py-1"
          classList={{ "opacity-50": props.entry.hidden || props.unavailable }}
        >
          <span
            aria-hidden="true"
            class="flex w-7 shrink-0 justify-center text-(--color-outl-fg)"
          >
            <ToolbarGlyph id={props.entry.id} icon={props.icon} />
          </span>
          <span class="flex min-w-0 flex-col">
            <span class="break-words text-body leading-tight text-(--color-outl-fg)">
              {props.entry.label}
            </span>
            <Show when={props.unavailable}>
              <span class="text-caption1 text-(--color-outl-fg-dim)">Unavailable</span>
            </Show>
          </span>
        </div>

        <div class="relative flex shrink-0 items-center">
          <button
            ref={up}
            type="button"
            aria-label={`Move ${props.entry.label} up`}
            disabled={props.first}
            class={MOVE}
            onClick={() => moveKeepingFocus(up, props.onMoveUp)}
          >
            <Icon path="m6 15 6-6 6 6" />
          </button>
          <button
            ref={down}
            type="button"
            aria-label={`Move ${props.entry.label} down`}
            disabled={props.last}
            class={MOVE}
            onClick={() => moveKeepingFocus(down, props.onMoveDown)}
          >
            <Icon path="m6 9 6 6 6-6" />
          </button>
          <Show when={props.entry.kind === "command"}>
            <button
              type="button"
              aria-label={`Remove ${props.entry.label}`}
              class={`${CONTROL} text-(--color-outl-destructive)`}
              onClick={() => props.onRemove()}
            >
              <Icon path="M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM8 12h8" />
            </button>
          </Show>
          <button
            type="button"
            role="switch"
            aria-checked={!props.entry.hidden}
            aria-label={`Show ${props.entry.label}`}
            class={`${CONTROL} pl-1`}
            onClick={() => props.onToggle()}
          >
            <IosToggle on={!props.entry.hidden} />
          </button>
        </div>
      </div>
    </div>
  );
}

function Icon(props: { path: string }): JSX.Element {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      width="20"
      height="20"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
    >
      <path d={props.path} />
    </svg>
  );
}
