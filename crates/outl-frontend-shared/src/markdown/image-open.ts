import type { JSX } from "solid-js";

/** Opens a rendered image somewhere larger. `src` is what the `<img>`
 *  shows (a local asset's `data:` URL, never its `assets/…` href), so
 *  the receiver can draw it without a second backend round-trip. */
export type ImageOpenHandler = (src: string, alt: string) => void;

/**
 * Tap handling for a block `<img>`, when the client wants one.
 *
 * Returns `{}` without a handler, so the image stays inert and a tap
 * falls through to the row exactly as it always did (the desktop).
 * With one, the tap is the image's: it stops at the `<img>` so it does
 * not also start an edit on the row underneath.
 */
export function imageOpenAttrs(
  src: string,
  alt: string,
  onImageOpen?: ImageOpenHandler,
): JSX.ImgHTMLAttributes<HTMLImageElement> {
  if (!onImageOpen) return {};
  return {
    onClick: (e: MouseEvent) => {
      e.stopPropagation();
      onImageOpen(src, alt);
    },
  };
}
