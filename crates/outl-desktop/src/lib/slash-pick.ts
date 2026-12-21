import type { PluginCommand } from "@outl/shared/api/types";

/** Where `picked` sits in `rows`, or the first row when it is not there. */
export function slashPickIndex(rows: PluginCommand[], picked: PluginCommand | undefined): number {
  const at = rows.findIndex(
    (c) => c.plugin_id === picked?.plugin_id && c.command_id === picked?.command_id,
  );
  return Math.max(at, 0);
}
