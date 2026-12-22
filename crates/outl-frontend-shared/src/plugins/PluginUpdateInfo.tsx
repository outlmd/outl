/**
 * `<PluginUpdateInfo />` — the version line at the top of a plugin's
 * Settings panel, shared by desktop + mobile.
 *
 * Shows `Version <installed>`; when the backend knows a newer one it adds
 * `<latest> available` and an `Update` button. The click only reports
 * `onUpdate`: the client's update flow asks, installs and shows the
 * permission block, so this stays a dumb view.
 */
import { Show, type JSX } from "solid-js";

import { pluginUpdateFor } from "./update-check";

interface PluginUpdateInfoProps {
  pluginId: string;
  /** Installed version, `null` when the lockfile does not record one. */
  installed: string | null;
  /** The client's busy state: another action on this plugin is running. */
  busy?: boolean;
  /** This plugin's update is running. */
  updating?: boolean;
  onUpdate: (update: { id: string; name: string; from: string; to: string }) => void;
}

export function PluginUpdateInfo(props: PluginUpdateInfoProps): JSX.Element {
  return (
    <div class="outl-plugin-settings__version">
      <span>Version {props.installed ?? "unknown"}</span>
      <Show when={pluginUpdateFor(props.pluginId)}>
        {(u) => (
          <>
            <span class="outl-plugin-settings__hint">{u().latest} available</span>
            <button
              type="button"
              class="outl-plugin-settings__btn"
              disabled={props.busy || props.updating}
              onClick={() =>
                props.onUpdate({
                  id: u().id,
                  name: u().name,
                  from: props.installed ?? u().installed,
                  to: u().latest,
                })
              }
            >
              {props.updating ? "Updating…" : "Update"}
            </button>
          </>
        )}
      </Show>
    </div>
  );
}
