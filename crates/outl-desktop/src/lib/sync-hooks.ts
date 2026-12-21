import { pluginSyncHooks } from "@outl/shared/api/commands";
import { createCoalesced } from "@outl/shared/plugins/coalesce";
import { repeatSyncReply } from "@outl/shared/plugins/sync-hooks";

/**
 * The plugins' `onOp` sweep, one in flight at a time. Every commit asks for
 * one, and a sweep takes as long as the plugins do; a second caller shares
 * one trailing sweep instead of piling another call onto the host.
 */
export const syncHooks = createCoalesced((pageId: string | null) => pluginSyncHooks(pageId), repeatSyncReply);
