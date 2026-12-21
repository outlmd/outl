/**
 * How many plugin `ctx.ui.render` overlays may be alive at once.
 *
 * Each one is a full-viewport iframe running author JS. A plugin that emits
 * on every op would otherwise stack them faster than their 6 s timers retire
 * them, so past this many the oldest goes first.
 */
export const MAX_PLUGIN_OVERLAYS = 3;

/** The newest {@link MAX_PLUGIN_OVERLAYS} entries of `live`, oldest first. */
export function keepNewest<T>(live: readonly T[]): T[] {
  return live.slice(-MAX_PLUGIN_OVERLAYS);
}
