/**
 * What a plugin run that changed nothing still has to say.
 *
 * A timer, a bootstrap run or a hook that a limit stopped abandons its
 * writes, so nothing is re-read and nothing in the app moves. The line that
 * says why (and the one the last crash left for the next launch) comes on its
 * own `plugin-notice` event, and lands where a command's reply lands: the
 * error toast.
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import { setAppState } from "./store";

/** The payload of `plugin-notice`, as `PluginNotice` serializes it. */
export interface PluginNotice {
  notifications: string[];
  errors: string[];
}

/** Put one notice where a command's reply puts its lines. */
export function applyPluginNotice(notice: PluginNotice): void {
  for (const note of notice.notifications) setAppState("lastError", note);
  for (const err of notice.errors) setAppState("lastError", `plugin: ${err}`);
}

/** Subscribe `plugin-notice`. Call the result on shell cleanup. */
export function installPluginNotices(): Promise<UnlistenFn> {
  return listen<PluginNotice>("plugin-notice", (event) =>
    applyPluginNotice(event.payload),
  );
}
