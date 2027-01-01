/**
 * The commands a phone user can put on the keyboard toolbar: the app's
 * own (the switcher's action rows) and those installed plugins
 * contribute.
 */
import { pluginList } from "@outl/shared/api/commands";
import {
  commandItemId,
  pluginItemId,
  type ToolbarCommandDescriptor,
} from "@outl/shared/toolbar";

import { MOBILE_ACTIONS } from "./palette-actions";

export function builtinCommandDescriptors(): ToolbarCommandDescriptor[] {
  return MOBILE_ACTIONS.map((row) => ({
    id: commandItemId(row.action),
    label: row.label,
    icon: row.action,
    keywords: row.keywords.split(" "),
  }));
}

/** Rejects when the plugin list cannot be read, so a caller can keep
 *  the list it already has. */
export async function loadToolbarCommands(): Promise<ToolbarCommandDescriptor[]> {
  const plugins = await pluginList();
  return [
    ...builtinCommandDescriptors(),
    ...plugins.map((p) => ({
      id: pluginItemId(p.plugin_id, p.command_id),
      // A blank title would leave the button without an accessible name.
      label: p.title.trim() || p.command_id,
      keywords: [p.plugin_id, p.command_id],
    })),
  ];
}
