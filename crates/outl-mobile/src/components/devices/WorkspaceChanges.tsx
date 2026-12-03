/**
 * "Changes in this workspace": what the op log holds from each device.
 *
 * Reads the one `deviceActivity()` the sheet already loads. The op log
 * knows actors, not device kinds, so only the local actor gets a phone
 * glyph and the rest share a generic one.
 */

import { For, Show, createMemo } from "solid-js";

import type { DeviceActivity } from "@outl/shared/api/trust";
import { fmtCount } from "@outl/shared/peers";
import { deviceLabel, relativeAgo } from "@outl/shared/trust";

import {
  contributionShares,
  formatTotalChanges,
  relativeBarPct,
  segmentColors,
  totalOps,
} from "./devices-model";
import { DeviceSquareIcon, InfoIcon, PhoneIcon } from "./icons";

/** Thin enough that a one-op actor is still a visible sliver. */
const MIN_SEGMENT_PCT = 2;
const MIN_BAR_PCT = 3;

interface WorkspaceChangesProps {
  /** `undefined` while the op-log read is in flight. */
  activity: DeviceActivity | undefined;
  nowMs?: number;
}

export function WorkspaceChanges(props: WorkspaceChangesProps) {
  const actors = () => props.activity?.actors ?? [];
  const colors = createMemo(() => segmentColors(actors()));
  const max = () => actors().reduce((m, a) => Math.max(m, a.ops), 0);
  return (
    <section class="mb-5" aria-label="Changes in this workspace">
      <div class="mb-2 flex items-baseline justify-between gap-3">
        <h3 class="text-caption2 font-semibold uppercase tracking-wider text-(--color-outl-fg-dim)">
          Changes in this workspace
        </h3>
        <Show when={props.activity && actors().length > 0}>
          <span class="text-caption1 tabular-nums text-(--color-outl-fg-dim)">
            {formatTotalChanges(totalOps(actors()))}
          </span>
        </Show>
      </div>
      <Show
        when={props.activity}
        fallback={<p class="text-footnote text-(--color-outl-fg-dim)">Reading the op log…</p>}
      >
        <Show when={actors().length > 0}>
          <div
            role="img"
            aria-label="Share of changes by device"
            class="mb-3 flex h-2.5 gap-px overflow-hidden rounded-full"
            style={{ background: "color-mix(in srgb, var(--color-outl-fg) 8%, transparent)" }}
          >
            <For each={contributionShares(actors(), MIN_SEGMENT_PCT)}>
              {(pct, i) => (
                <span
                  class="block h-full"
                  data-segment
                  style={{ width: `${pct}%`, background: colors()[i()] }}
                />
              )}
            </For>
          </div>
          <ul class="flex flex-col gap-2">
            <For each={actors()}>
              {(a) => (
                <li
                  class="rounded-xl border border-(--color-outl-border) bg-(--color-outl-bg-elev) px-3.5 py-2.5"
                  data-local={a.is_local ? "" : undefined}
                  style={
                    a.is_local ? { "box-shadow": "inset 3px 0 0 var(--color-outl-fg)" } : undefined
                  }
                >
                  <div class="flex items-center gap-2">
                    <span class="text-(--color-outl-fg-dim)">
                      {a.is_local ? <PhoneIcon /> : <DeviceSquareIcon />}
                    </span>
                    <span class="min-w-0 flex-1 truncate text-code font-medium">
                      {deviceLabel(a)}
                    </span>
                    <span class="shrink-0 text-caption1 text-(--color-outl-fg-dim)">
                      {relativeAgo(a.last_at_ms, props.nowMs)}
                    </span>
                  </div>
                  <div class="mt-2 flex items-center gap-3">
                    <div
                      class="h-[7px] flex-1 overflow-hidden rounded-full"
                      style={{
                        background: "color-mix(in srgb, var(--color-outl-fg) 8%, transparent)",
                      }}
                    >
                      <div
                        class="h-full rounded-full"
                        style={{
                          width: `${relativeBarPct(a.ops, max(), MIN_BAR_PCT)}%`,
                          background: a.is_local
                            ? "var(--color-outl-fg)"
                            : "var(--color-outl-accent)",
                        }}
                      />
                    </div>
                    <span class="min-w-10 text-right text-caption1 tabular-nums text-(--color-outl-fg-dim)">
                      {fmtCount(a.ops)}
                    </span>
                  </div>
                </li>
              )}
            </For>
          </ul>
          <Show when={!props.activity!.complete}>
            <p class="mt-2 flex items-center gap-1 text-caption2 text-(--color-outl-fg-dim)">
              <InfoIcon size={12} />
              Counts since the last snapshot on this device.
            </p>
          </Show>
        </Show>
      </Show>
    </section>
  );
}
