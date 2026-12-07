/**
 * Class strings the desktop chrome shares between components, so a chip
 * or a popup looks the same wherever it is drawn.
 *
 * Palette tokens only (invariant 13): `--color-outl-border`,
 * `--color-outl-bg-elev`. The chip classes moved to `@outl/shared/backlink-filter`
 * (the phone draws the same chips) and are re-exported here so
 * `GraphPanel.tsx` imports them from where it always did.
 */

export { filterChipClass, type FilterChipState } from "@outl/shared/backlink-filter";

/** The popup card's look, without its position or width (the caller owns those). */
export const POPUP_SHELL_CLASS =
  "max-h-56 overflow-y-auto rounded-pop border border-(--color-outl-border)/60 bg-(--color-outl-bg-elev) p-1 text-chrome shadow-pop";
