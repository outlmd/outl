import { pluginSyncHooks } from "@outl/shared/api/commands";
import { createCoalesced } from "@outl/shared/plugins/coalesce";
import { repeatSyncReply } from "@outl/shared/plugins/sync-hooks";

/**
 * The plugins' `onOp` sweep after a commit, one in flight at a time. A
 * second commit during a sweep shares one trailing sweep: its op may have
 * landed after the running sweep read the log, so it is not dropped.
 */
export const syncHooks = createCoalesced((pageId: string | null) => pluginSyncHooks(pageId), repeatSyncReply);
