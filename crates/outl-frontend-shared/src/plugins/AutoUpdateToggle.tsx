/**
 * `<AutoUpdateToggle />` — "Update plugins automatically", shared by desktop
 * and mobile. Off by default and per device (the backend keeps it in
 * `config.toml`, never in the synced lockfile). It owns its read and write;
 * a failure goes to `onError`, which each client shows like its other plugin
 * errors.
 */
import { createSignal, onMount, type JSX } from "solid-js";

import { pluginAutoUpdateGet, pluginAutoUpdateSet } from "../api/commands-plugins";

export function AutoUpdateToggle(props: {
  onError: (message: string) => void;
  class?: string;
}): JSX.Element {
  const [enabled, setEnabled] = createSignal(false);
  const [busy, setBusy] = createSignal(false);

  onMount(async () => {
    try {
      setEnabled(await pluginAutoUpdateGet());
    } catch (e) {
      props.onError(e instanceof Error ? e.message : String(e));
    }
  });

  async function change(box: HTMLInputElement) {
    const next = box.checked;
    setBusy(true);
    try {
      await pluginAutoUpdateSet(next);
      setEnabled(next);
    } catch (e) {
      box.checked = !next;
      props.onError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <label class={props.class ?? "outl-plugin-settings__label"} title="Only updates that ask for no new permissions.">
      <input
        type="checkbox"
        checked={enabled()}
        disabled={busy()}
        onChange={(e) => void change(e.currentTarget)}
      />{" "}
      Update plugins automatically
      <span class="outl-plugin-settings__hint"> Only updates that ask for no new permissions.</span>
    </label>
  );
}
