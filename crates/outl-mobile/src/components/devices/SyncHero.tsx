/**
 * The status card: one glance at whether anything is reachable or moving.
 * Pure: a `HeroModel` in, a card out.
 */

import { Show } from "solid-js";

import type { HeroModel } from "./devices-model";

export function SyncHero(props: { model: HeroModel }) {
  const tone = () => props.model.tone;
  return (
    <div
      class="mb-4 flex items-start gap-3 rounded-2xl border px-4 py-3.5"
      data-state={props.model.state}
      style={{
        background: `color-mix(in srgb, ${tone()} 12%, transparent)`,
        "border-color": `color-mix(in srgb, ${tone()} 25%, transparent)`,
      }}
    >
      <span class="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center" aria-hidden="true">
        <Show
          when={props.model.spinner}
          fallback={
            <span class="block h-3.5 w-3.5 rounded-full" style={{ background: tone() }} />
          }
        >
          {/* Under reduced motion the spin stops and this is a static ring
              with one coloured arc, which still reads as "working". */}
          <span
            class="block h-5 w-5 animate-spin rounded-full border-2 motion-reduce:animate-none"
            style={{
              "border-color": `color-mix(in srgb, ${tone()} 25%, transparent)`,
              "border-top-color": tone(),
            }}
          />
        </Show>
      </span>
      <div class="min-w-0 flex-1">
        <span
          role="status"
          aria-live="polite"
          class="block text-callout font-semibold leading-snug text-(--color-outl-fg)"
        >
          {props.model.title}
        </span>
        <Show when={props.model.subtitle}>
          {(text) => (
            <p
              class="mt-0.5 break-words text-footnote"
              style={{
                color:
                  props.model.subtitleTone === "warn"
                    ? "var(--color-outl-warn)"
                    : "var(--color-outl-fg-dim)",
              }}
            >
              {text()}
            </p>
          )}
        </Show>
        <Show when={props.model.progress}>
          {(p) => (
            <div class="mt-2.5">
              <div
                role="progressbar"
                aria-label="Download progress"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={Math.round(p().pct)}
                class="h-1.5 overflow-hidden rounded-full"
                style={{ background: "color-mix(in srgb, var(--color-outl-fg) 10%, transparent)" }}
              >
                <div
                  class="h-full rounded-full"
                  style={{ width: `${p().pct}%`, background: tone() }}
                />
              </div>
              <p class="mt-1 text-right text-caption2 tabular-nums text-(--color-outl-fg-dim)">
                {p().received} / {p().total}
              </p>
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}
