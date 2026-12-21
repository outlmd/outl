/**
 * Tells the plugin thread whether the app is in the foreground.
 *
 * A mobile OS gives a backgrounded app no ticks, so plugin timers wait for
 * the next `true`, which runs the due ones once (`plugin_set_foreground`).
 * Best-effort: a host with no plugins has nothing to gate, and a failed call
 * must never reach the user.
 */

import { invoke } from "@tauri-apps/api/core";

function report(active: boolean): void {
  invoke("plugin_set_foreground", { active }).catch((error) => {
    console.warn("plugin_set_foreground failed", error);
  });
}

/** Report the current state now, then every `visibilitychange`. Returns the uninstall. */
export function installPluginForeground(): () => void {
  const sync = () => report(document.visibilityState === "visible");
  sync();
  document.addEventListener("visibilitychange", sync);
  return () => document.removeEventListener("visibilitychange", sync);
}
