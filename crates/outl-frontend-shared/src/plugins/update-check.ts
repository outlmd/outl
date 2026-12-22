/**
 * "Plugin updates available" list, shared by both clients.
 *
 * The backend owns the check (when, how often, and whether to apply an
 * update on its own). This module only holds the list it last emitted on the
 * `plugin-updates` event, so every surface reads one signal.
 */
import { listen } from "@tauri-apps/api/event";
import { createSignal } from "solid-js";

import { hasActionableUpdate, pluginUpdatesRecheck } from "../api/commands-plugins";
import type { PluginUpdate, RegistryItem } from "../api/plugins";

const EVENT = "plugin-updates";

const [updates, setUpdates] = createSignal<PluginUpdate[]>([]);

/** How many installed plugins have an update this outl can run. */
export const pluginUpdateCount = () => updates().length;

/** The update waiting for an installed plugin, if any. */
export function pluginUpdateFor(id: string): PluginUpdate | undefined {
  return updates().find((u) => u.id === id);
}

function askBackend(): void {
  pluginUpdatesRecheck().catch((error) => console.warn("plugin_updates_recheck failed", error));
}

/** Forget what was learned and ask again: the workspace changed. */
export function recheckPluginUpdates(): void {
  setUpdates([]);
  askBackend();
}

/** The marketplace just listed the registry: make the list match the rows on screen. */
export function syncPluginUpdateCount(items: readonly RegistryItem[]): void {
  const known = updates();
  setUpdates(
    items.filter(hasActionableUpdate).flatMap((i) => {
      if (!i.update) return [];
      // The registry row has no permission diff: keep the one the backend sent.
      const seen = known.find((u) => u.id === i.id && u.latest === i.update);
      return [
        {
          id: i.id,
          name: i.name,
          installed: i.installed_version ?? "",
          latest: i.update,
          new_permissions: seen?.new_permissions ?? [],
        },
      ];
    }),
  );
}

/** Follow the backend's list (call once the workspace is open). Returns the uninstall. */
export function installPluginUpdateCheck(): () => void {
  let stopped = false;
  let unlisten: (() => void) | null = null;
  listen<PluginUpdate[]>(EVENT, (e) => {
    if (Array.isArray(e.payload)) setUpdates(e.payload);
  })
    .then((off) => {
      if (stopped) {
        off();
        return;
      }
      unlisten = off;
      askBackend();
    })
    .catch((error) => console.warn("plugin-updates listen failed", error));
  return () => {
    stopped = true;
    unlisten?.();
    unlisten = null;
    setUpdates([]);
  };
}
