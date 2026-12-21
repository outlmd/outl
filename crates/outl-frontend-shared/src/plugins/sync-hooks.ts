import type { PluginSyncHooksReply } from "../api/plugins";

/**
 * What a commit that shared a hook sweep sees of its reply: the page view
 * (applying it twice is harmless), but not the overlays or errors the first
 * waiter already played.
 */
export function repeatSyncReply(reply: PluginSyncHooksReply): PluginSyncHooksReply {
  return { ...reply, views: [], errors: [] };
}
