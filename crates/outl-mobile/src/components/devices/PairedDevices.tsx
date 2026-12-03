/**
 * The paired devices, as compact cards. Their status comes from the same
 * `peerStatus` answer the hero reads.
 *
 * Removal is per-device (issue 158): it stops *this* device syncing with
 * the other and nothing more. A bare "Remove" reads as "cut it off", which
 * is a promise no client can keep, so the scope note stays, behind an info
 * button instead of in front of the list.
 */

import { For, Show, createSignal } from "solid-js";

import type { PeerDto, PeerStatusDto } from "@outl/shared/api/types";
import { pendingLabel } from "@outl/shared/peers";

import { peerDotColor } from "./devices-model";
import { InfoIcon } from "./icons";

interface PairedDevicesProps {
  peers: PeerDto[];
  statusByNodeId: ReadonlyMap<string, PeerStatusDto>;
  onRemove: (nodeId: string) => void;
}

const NOTE_ID = "devices-remove-note";

export function PairedDevices(props: PairedDevicesProps) {
  const [noteOpen, setNoteOpen] = createSignal(false);
  return (
    <Show
      when={props.peers.length > 0}
      fallback={
        <p class="mb-5 text-[13px] text-(--color-outl-fg-dim)">
          No paired devices yet. Tap Scan to add one.
        </p>
      }
    >
      <section class="mb-5" aria-label="Paired devices">
        <div class="mb-2 flex items-center justify-between">
          <h3 class="text-[11px] font-semibold uppercase tracking-wider text-(--color-outl-fg-dim)">
            Paired
          </h3>
          <button
            type="button"
            aria-label="What removing a device does"
            aria-expanded={noteOpen()}
            aria-controls={NOTE_ID}
            onClick={() => setNoteOpen((v) => !v)}
            class="-my-3 -mr-3 flex h-11 w-11 items-center justify-center text-(--color-outl-fg-dim) active:opacity-60"
          >
            <InfoIcon />
          </button>
        </div>
        <ul class="flex flex-col gap-2">
          <For each={props.peers}>
            {(peer) => {
              const status = () => props.statusByNodeId.get(peer.node_id);
              const name = () => peer.alias ?? "Unnamed device";
              return (
                <li class="flex items-center gap-3 rounded-xl border border-(--color-outl-border) bg-(--color-outl-bg-elev) py-1 pl-3.5 pr-1">
                  <span
                    class="h-2.5 w-2.5 shrink-0 rounded-full"
                    style={{ background: peerDotColor(status()) }}
                    aria-hidden="true"
                  />
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-[15px] font-medium">{name()}</span>
                    <span class="block text-[12px] text-(--color-outl-fg-dim)">
                      {pendingLabel(status())}
                      <Show when={status()?.online && status()?.rtt_ms != null}>
                        <span class="tabular-nums">
                          {pendingLabel(status()) ? " · " : ""}
                          {status()!.rtt_ms} ms
                        </span>
                      </Show>
                    </span>
                  </span>
                  <button
                    type="button"
                    aria-label={`Remove ${name()}`}
                    onClick={() => props.onRemove(peer.node_id)}
                    class="min-h-11 px-3 text-[13px] font-medium text-(--color-outl-destructive) active:opacity-60"
                  >
                    Remove
                  </button>
                </li>
              );
            }}
          </For>
        </ul>
        <Show when={noteOpen()}>
          <p id={NOTE_ID} class="mt-2 text-[12px] text-(--color-outl-fg-dim)">
            Removing a device only stops <em>this</em> device syncing with it. Your other
            devices keep their own list, so remove it there too. It also keeps the copy of
            your notes it already has.
          </p>
        </Show>
      </section>
    </Show>
  );
}
