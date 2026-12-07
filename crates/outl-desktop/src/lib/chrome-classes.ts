/**
 * Class strings the desktop chrome shares between components, so a chip
 * or a popup looks the same wherever it is drawn.
 *
 * Palette tokens only (invariant 13): `bg-selected`, `text-selected-fg`,
 * `--color-outl-border`, `--color-outl-bg-elev`. The exclude chip is
 * deliberately neutral. Its polarity is the "not " text marker, and
 * `destructive` is reserved for "cannot be undone" (`DESIGN.md`), which
 * an exclude chip is not: one × undoes it.
 */

export type FilterChipState = "off" | "on" | "exclude";

const CHIP_BASE = "rounded-full px-2.5 py-0.5";

export function filterChipClass(state: FilterChipState): string {
  switch (state) {
    case "on":
      return `${CHIP_BASE} bg-selected text-selected-fg`;
    case "exclude":
      return `${CHIP_BASE} border border-(--color-outl-border)`;
    case "off":
      return `${CHIP_BASE} opacity-70 hover:opacity-100`;
  }
}

/** The popup card's look, without its position or width (the caller owns those). */
export const POPUP_SHELL_CLASS =
  "max-h-56 overflow-y-auto rounded-pop border border-(--color-outl-border)/60 bg-(--color-outl-bg-elev) p-1 text-chrome shadow-pop";
