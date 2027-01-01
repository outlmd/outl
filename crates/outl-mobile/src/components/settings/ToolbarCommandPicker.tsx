/**
 * Full-screen "Add Command" list. Top-anchored, so the search field stays
 * put while the keyboard covers the bottom of the screen.
 */

import { For, Show, createSignal, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import type { ToolbarCommandDescriptor } from "@outl/shared/toolbar";

import { useKeyboardInset } from "../../lib/viewport";
import { ToolbarGlyph } from "../ToolbarGlyph";

/** Every word of `query` must appear in the label or a keyword. */
function matches(command: ToolbarCommandDescriptor, query: string): boolean {
  const haystack = [command.label, ...(command.keywords ?? [])].join(" ").toLowerCase();
  return query
    .toLowerCase()
    .split(/\s+/)
    .every((word) => haystack.includes(word));
}

export function ToolbarCommandPicker(props: {
  /** Commands not yet on this row. */
  commands: ToolbarCommandDescriptor[];
  onPick: (id: string) => void;
  onClose: () => void;
}): JSX.Element {
  const [query, setQuery] = createSignal("");
  const keyboardInset = useKeyboardInset();
  const results = () => props.commands.filter((c) => matches(c, query().trim()));

  return (
    <Portal>
      <div
        class="outl-fade-in fixed inset-0 z-[58] flex flex-col bg-(--color-outl-bg)"
        role="dialog"
        aria-modal="true"
        aria-label="Add Command"
        style={{
          "padding-top": "max(var(--safe-area-inset-top), 12px)",
          "padding-left": "var(--safe-area-inset-left)",
          "padding-right": "var(--safe-area-inset-right)",
        }}
      >
        <div class="outl-chrome-type grid shrink-0 grid-cols-[1fr_auto_1fr] items-center px-2">
          <button
            type="button"
            onClick={() => props.onClose()}
            class="flex min-h-11 items-center justify-self-start px-2 text-body text-(--color-outl-accent) active:opacity-50"
          >
            Cancel
          </button>
          <h2 class="text-body font-semibold text-(--color-outl-fg)">Add Command</h2>
        </div>
        <div class="shrink-0 px-4 py-2">
          <input
            type="search"
            aria-label="Search commands"
            placeholder="Search"
            enterkeyhint="search"
            autocorrect="off"
            autocapitalize="off"
            spellcheck={false}
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
            class="min-h-11 w-full rounded-xl bg-(--color-outl-bg-elev) px-3 text-body text-(--color-outl-fg) placeholder:text-(--color-outl-fg-dimmer)"
          />
        </div>
        <div
          class="ios-scroll min-h-0 flex-1 overflow-y-auto"
          style={{
            "padding-bottom": `max(var(--safe-area-inset-bottom), ${keyboardInset()}px, 24px)`,
          }}
        >
          <Show
            when={results().length > 0}
            fallback={
              <p class="px-8 py-6 text-center text-subheadline text-(--color-outl-fg-dim)">
                {props.commands.length === 0
                  ? "Every command is already on this toolbar."
                  : "No matching commands."}
              </p>
            }
          >
            <div class="mx-4 mt-1 overflow-hidden rounded-xl bg-(--color-outl-bg-elev)">
              <For each={results()}>
                {(command) => (
                  <button
                    type="button"
                    data-command={command.id}
                    onClick={() => props.onPick(command.id)}
                    class="flex min-h-11 w-full items-center gap-3 border-t border-(--color-outl-border)/40 px-4 py-2 text-left first:border-t-0 active:bg-(--color-outl-border)/30"
                  >
                    <span
                      aria-hidden="true"
                      class="flex w-7 shrink-0 justify-center text-(--color-outl-fg)"
                    >
                      <ToolbarGlyph id={command.id} icon={command.icon} />
                    </span>
                    <span class="min-w-0 flex-1 text-body text-(--color-outl-fg)">
                      {command.label}
                    </span>
                  </button>
                )}
              </For>
            </div>
          </Show>
        </div>
      </div>
    </Portal>
  );
}
