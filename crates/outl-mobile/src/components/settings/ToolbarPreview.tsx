/** A still picture of the capsule above the keyboard, as configured. */

import { For, Show, type JSX } from "solid-js";
import {
  PINNED_FIRST,
  PINNED_LAST,
  type ToolbarContext,
  type ToolbarEntry,
} from "@outl/shared/toolbar";

import { FadingScrollRow } from "../FadingScrollRow";
import { ToolbarGlyph } from "../ToolbarGlyph";
import { GroupHeader } from "./ios-list";

export function ToolbarPreview(props: {
  /** The visible middle buttons, in order. */
  entries: ToolbarEntry[];
  iconOf: (id: string) => string | undefined;
  /** The row shown. A change sends the strip back to its start. */
  context: ToolbarContext;
}): JSX.Element {
  return (
    <div class="mb-6">
      <GroupHeader>Preview</GroupHeader>
      <div aria-hidden="true" data-testid="toolbar-preview" class="mx-3 flex justify-center">
        <div class="flex max-w-full items-center gap-1 rounded-full bg-(--color-outl-bg-elev) px-2 py-1 shadow-[var(--shadow-capsule)]">
          <Face id={PINNED_FIRST} />
          <FadingScrollRow resetKey={props.context}>
            <For each={props.entries.map((e) => e.id)}>
              {(id) => <Face id={id} icon={props.iconOf(id)} />}
            </For>
          </FadingScrollRow>
          <Face id={PINNED_LAST} />
        </div>
      </div>
      <Show when={props.entries.length === 0}>
        <p class="px-8 pt-2 text-center text-caption1 text-(--color-outl-fg-dim)">
          All buttons are hidden. Only New line and Hide keyboard will show.
        </p>
      </Show>
    </div>
  );
}

function Face(props: { id: string; icon?: string }): JSX.Element {
  return (
    <span
      data-preview-item={props.id}
      class="flex h-9 w-10 shrink-0 items-center justify-center rounded-full"
      classList={{
        "text-(--color-outl-fg)": props.id !== "delete",
        "text-(--color-outl-destructive)": props.id === "delete",
      }}
    >
      <ToolbarGlyph id={props.id} icon={props.icon} />
    </span>
  );
}
