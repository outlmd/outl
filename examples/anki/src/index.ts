/**
 * Anki: an outl example plugin that keeps Anki notes in step with `#card`
 * blocks. outl is the source, and nothing comes back from Anki but the note id.
 *
 * The slash command and the timer run the same command. This file only wires;
 * `cards` reads the workspace, `markup` turns text into field HTML, `anki`
 * talks to AnkiConnect and `sync` decides what to write.
 */

import { definePlugin, type PluginContext } from "@outl/plugin-sdk";
import { syncCards } from "./sync";

/**
 * How long a run may hold the lock: the host's own budget for a command.
 *
 * Today's host finishes one turn before it starts the next, and the lock is for
 * the SDK's promise that every call may wait. It expires because a run the host
 * stops never reaches its `finally`.
 */
const LOCK_MS = 120_000;

export default definePlugin({
  activate(ctx: PluginContext) {
    let runningSince: number | null = null;

    ctx.commands.register("anki-sync", async () => {
      const now = Date.now();
      if (runningSince !== null && now - runningSince < LOCK_MS) {
        ctx.log.info("Anki: a sync is already running, skipped");
        return;
      }
      runningSince = now;
      try {
        await syncCards(ctx);
      } catch (e) {
        // The host drops a rejected promise without a word.
        ctx.log.error(`Anki sync failed: ${String(e)}`);
        ctx.ui.notify(`Anki sync failed: ${String(e)}`);
      } finally {
        runningSince = null;
      }
    });
  },
});
