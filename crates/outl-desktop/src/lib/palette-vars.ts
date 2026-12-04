/**
 * Read the installed theme's colours from JavaScript, for surfaces CSS
 * cannot paint (a `<canvas>`).
 *
 * `applyPaletteToRoot` (`@outl/shared/theme`) is the only writer of the
 * `--color-outl-*` tokens, and it writes them as inline style on
 * `<html>`. So this reads them back from there and never holds a colour
 * of its own: a canvas fed by it shows the same token, with the same
 * meaning, as every element styled through Tailwind (invariant 13).
 */

import { paletteVar } from "@outl/shared/theme";

/** The current value of each palette field, by its snake_case name.
 *  A token the theme does not set reads as `""`. */
export function readPaletteVars<K extends string>(fields: readonly K[]): Record<K, string> {
  const style = getComputedStyle(document.documentElement);
  const out = {} as Record<K, string>;
  for (const f of fields) out[f] = style.getPropertyValue(paletteVar(f)).trim();
  return out;
}

/** Call `cb` whenever a palette is installed. Returns a dispose. */
export function onPaletteChange(cb: () => void): () => void {
  const observer = new MutationObserver(() => cb());
  observer.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["style"],
  });
  return () => observer.disconnect();
}
