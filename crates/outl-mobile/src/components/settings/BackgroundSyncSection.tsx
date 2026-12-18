/**
 * "Background sync": the last windows the system let outl run in.
 *
 * Read-only on purpose. A row is a fact about something that already
 * happened, so there is nothing to tap and nothing to focus; the sheet
 * around it owns scrolling. Every word and every colour decision is
 * `describeWindow`'s (`lib/bg-sync-windows.ts`), so this file paints and
 * nothing else.
 *
 * Props are read through the getter, never destructured: the sheet hands
 * over a fresh list each time it opens, and a destructured `windows`
 * would keep painting the first one.
 */

import { For, Show, type JSX } from "solid-js";

import { GroupFooter } from "./ios-list";
import {
  bgToneColor,
  describeWindow,
  type BgSyncWindow,
} from "../../lib/bg-sync-windows";

export const BG_SYNC_EMPTY_TEXT = "No background window has run yet.";

export function BackgroundSyncSection(props: {
  /** Newest first, as the backend returns them. */
  windows: BgSyncWindow[];
  /** What "ago" is measured from; the sheet fixes it at the moment it read. */
  nowMs: number;
}): JSX.Element {
  return (
    <section aria-label="Background sync">
      <div class="mx-4 overflow-hidden rounded-xl bg-(--color-outl-bg-elev)">
        <Show
          when={props.windows.length > 0}
          fallback={
            <p class="px-4 py-3.5 text-body text-(--color-outl-fg-dim)">{BG_SYNC_EMPTY_TEXT}</p>
          }
        >
          <ul>
            <For each={props.windows}>
              {(w) => {
                const row = () => describeWindow(w, props.nowMs);
                return (
                  <li class="group/row pl-4">
                    <div class="flex flex-col gap-0.5 border-t border-(--color-outl-border)/40 py-3 pr-4 group-first/row:border-t-0">
                      <div class="flex items-baseline justify-between gap-3">
                        <span class="flex min-w-0 items-center gap-2 text-body text-(--color-outl-fg)">
                          <span
                            aria-hidden="true"
                            class="h-2 w-2 shrink-0 rounded-full"
                            style={{ background: bgToneColor(row().tone) }}
                          />
                          <span class="truncate">{row().outcome}</span>
                        </span>
                        <span class="shrink-0 text-footnote text-(--color-outl-fg-dim)">
                          {row().when}
                        </span>
                      </div>
                      <span class="text-footnote leading-snug tabular-nums text-(--color-outl-fg-dim)">
                        {row().kind} · {row().duration} · {row().traffic}
                        <Show when={row().coldStart}>
                          {(text) => <> · {text()}</>}
                        </Show>
                      </span>
                    </div>
                  </li>
                );
              }}
            </For>
          </ul>
        </Show>
      </div>

      <GroupFooter>What the system let outl do while the app was closed.</GroupFooter>
    </section>
  );
}
