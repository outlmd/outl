/**
 * Run a plugin command from a chord, a slash row or the palette.
 *
 * The one owner of the three rules a command that takes seconds needs:
 * a second trigger of the same command while one is in flight is ignored,
 * the in-flight set is readable (the status bar shows it), and the reply
 * goes through `applyPluginReply`, so it never repaints a page the user
 * left nor a block they are typing in.
 */
import { pluginRun } from "@outl/shared/api/commands";
import type { PluginRunReply } from "@outl/shared/api/types";
import { createSingleFlight } from "@outl/shared/plugins/single-flight";

import { appState, setAppState } from "./store";
import { applyPluginReply } from "./view-guard";

const flight = createSingleFlight();

/** `plugin_id:command_id` of every command still running. */
export const runningPluginCommands = flight.running;

/** Resolves the reply, or `undefined` when ignored as a repeat or on failure. */
export async function runPluginCommand(
  pluginId: string,
  commandId: string,
): Promise<PluginRunReply | undefined> {
  try {
    const reply = await flight.run(`${pluginId}:${commandId}`, () =>
      pluginRun(pluginId, commandId, appState.page?.id ?? null),
    );
    if (reply) applyPluginReply(reply);
    return reply;
  } catch (e) {
    setAppState("lastError", e instanceof Error ? e.message : String(e));
    return undefined;
  }
}
