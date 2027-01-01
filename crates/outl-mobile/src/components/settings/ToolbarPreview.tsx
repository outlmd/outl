/** A still picture of the capsule above the keyboard, as configured. */

import { For, Show, type JSX } from "solid-js";
import { PINNED_FIRST, PINNED_LAST, type ToolbarEntry } from "@outl/shared/toolbar";

import { ToolbarGlyph } from "../ToolbarGlyph";

export function ToolbarPreview(props: {
  /** The visible middle buttons, in order. */
  entries: ToolbarEntry[];
  iconOf: (id: string) => string | undefined;
}): JSX.Element {
  return (
    <div class="mx-4 mb-6">
      <div aria-hidden="true" data-testid="toolbar-preview" class="flex justify-center">
        <div class="flex max-w-full items-center gap-1 rounded-full bg-(--color-outl-bg-elev) px-2 py-1 shadow-[var(--shadow-capsule)]">
          <Face id={PINNED_FIRST} />
          <div class="flex min-w-0 items-center gap-1 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
            <For each={props.entries.map((e) => e.id)}>
              {(id) => <Face id={id} icon={props.iconOf(id)} />}
            </For>
          </div>
          <Face id={PINNED_LAST} />
        </div>
      </div>
      <Show when={props.entries.length === 0}>
        <p class="px-4 pt-2 text-center text-caption1 text-(--color-outl-fg-dim)">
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
      class="flex h-9 w-10 shrink-0 items-center justify-center rounded-full text-(--color-outl-fg)"
      classList={{ "text-(--color-outl-destructive)": props.id === "delete" }}
    >
      <ToolbarGlyph id={props.id} icon={props.icon} />
    </span>
  );
}
