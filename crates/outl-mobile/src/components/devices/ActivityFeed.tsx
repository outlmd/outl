/** The compact live feed: who sent what, newest first, a handful of rows. */

import { For, Show } from "solid-js";

import type { PeerDto } from "@outl/shared/api/types";
import type { SyncFeedEntry } from "@outl/shared/peers";

import { feedForDisplay } from "./devices-model";
import { aliasFor, feedDetail } from "./sync-labels";

export function ActivityFeed(props: { feed: SyncFeedEntry[]; peers: PeerDto[] }) {
  return (
    <Show when={props.feed.length > 0}>
      <section class="mb-5" aria-label="Activity">
        <h3 class="mb-2 text-[11px] font-semibold uppercase tracking-wider text-(--color-outl-fg-dim)">
          Activity
        </h3>
        <ul class="flex flex-col gap-1">
          <For each={feedForDisplay(props.feed)}>
            {(entry) => (
              <li
                class="flex min-w-0 gap-1.5 text-[12px] text-(--color-outl-fg-dim)"
                data-phase={entry.event.phase}
              >
                <span class="shrink-0 font-medium text-(--color-outl-fg)">
                  {aliasFor(props.peers, entry.event.peer)}
                </span>
                <span aria-hidden="true">→</span>
                <span class="min-w-0 truncate">
                  {entry.pages.length > 0 ? entry.pages.join(", ") : feedDetail(entry.event)}
                </span>
              </li>
            )}
          </For>
        </ul>
      </section>
    </Show>
  );
}
