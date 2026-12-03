/**
 * The status hero, plus the live feed that explains it.
 *
 * This is the only place `createSyncProgress()` runs, and it is its own
 * component so the subscription lives exactly as long as the sheet is on
 * screen. `createSyncProgress` listens for `sync-progress` and its handler
 * calls `resolve_page_labels` once per received batch; in the sheet's own
 * body that ran from app start for a panel nobody had opened, and on iOS
 * every Tauri command is served from the main thread, so it competed with
 * the journal's first paint. Mounted under the sheet's `<Show>`, it
 * subscribes on the first open and `onCleanup`s on close. The hero needs
 * the same `current()` the feed does, so both render from here rather than
 * subscribing twice.
 */

import { createEffect, createMemo, createSignal, onCleanup, type JSX } from "solid-js";

import type { ActorActivity } from "@outl/shared/api/trust";
import type { PeerDto, PeerStatusDto } from "@outl/shared/api/types";
import { createSyncProgress } from "@outl/shared/peers";

import { ActivityFeed } from "./ActivityFeed";
import { heroModel, movedData } from "./devices-model";
import { SyncHero } from "./SyncHero";

interface SyncStatusProps {
  peers: PeerDto[];
  /** `null` before the first `peerStatus` answer. */
  statuses: readonly PeerStatusDto[] | null;
  /** `undefined` while the op-log read is in flight. */
  actors: readonly ActorActivity[] | undefined;
  /** A pass that moved data just ended; pending counts are stale. */
  onSynced: () => void;
  /** Rendered between the hero and the activity list. */
  children?: JSX.Element;
}

/** `navigator.onLine`, kept current while mounted. */
function createDeviceOnline(): () => boolean {
  const read = () => (typeof navigator === "undefined" ? true : navigator.onLine !== false);
  const [online, setOnline] = createSignal(read());
  const update = () => setOnline(read());
  window.addEventListener("online", update);
  window.addEventListener("offline", update);
  onCleanup(() => {
    window.removeEventListener("online", update);
    window.removeEventListener("offline", update);
  });
  return online;
}

export function SyncStatus(props: SyncStatusProps) {
  const sync = createSyncProgress();
  const deviceOnline = createDeviceOnline();

  const model = createMemo(() =>
    heroModel({
      current: sync.current(),
      statuses: props.statuses,
      peers: props.peers,
      deviceOnline: deviceOnline(),
      actors: props.actors,
    }),
  );

  // Peers whose running pass moved something. The journal's 3 s poll
  // runs a pass against every peer, and on a converged device nearly all
  // of them connect, send nothing and end `synced`; refreshing on each of
  // those re-counted the whole op log every three seconds while the sheet
  // was open. Only a pass that moved data changes what is pending.
  const moved = new Set<string>();
  createEffect(() => {
    const p = sync.current();
    if (!p) return;
    if (movedData(p)) {
      moved.add(p.peer);
      return;
    }
    const ended = p.phase === "synced" || p.phase === "failed" || p.phase === "interrupted";
    if (ended && moved.delete(p.peer)) props.onSynced();
  });

  return (
    <>
      <SyncHero model={model()} />
      {props.children}
      <ActivityFeed feed={sync.feed()} peers={props.peers} />
    </>
  );
}
