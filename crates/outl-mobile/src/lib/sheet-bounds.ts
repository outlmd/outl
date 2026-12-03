/**
 * The `max-height` of a bottom sheet that holds a text field.
 *
 * Such a sheet pads its bottom by the keyboard inset
 * (`useKeyboardInset`), so its rows sit above the keyboard. That padding
 * counts inside the card's `max-height`, so a plain `max-h-[80vh]` lost
 * the whole keyboard from the rows: in landscape the keyboard is taller
 * than the cap and the field itself had no height left.
 *
 * So the share of the screen grows by the inset, which keeps the visible
 * rows at the size they had with the keyboard down. The second arm keeps
 * the card's top below the status bar once share plus keyboard is more
 * than the screen.
 *
 * Where the platform shrinks the layout viewport for the keyboard
 * (`interactive-widget=resizes-content`), the inset reads 0 and `dvh`
 * already holds the smaller height, so the formula reduces to the
 * plain share.
 */
export function keyboardAwareMaxHeight(keyboardInset: number, share = 80): string {
  const inset = Number.isFinite(keyboardInset) ? Math.max(0, Math.round(keyboardInset)) : 0;
  return `min(calc(${share}dvh + ${inset}px), calc(100dvh - var(--safe-area-inset-top) - 12px))`;
}
