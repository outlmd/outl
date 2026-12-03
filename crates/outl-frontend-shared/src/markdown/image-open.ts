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
 *
 * The image is then the only way into the viewer, so it is a button
 * for a hardware keyboard and a screen reader too: focusable, named,
 * and opened by Enter or Space as well as a tap.
 */
export function imageOpenAttrs(
  src: string,
  alt: string,
  onImageOpen?: ImageOpenHandler,
): JSX.ImgHTMLAttributes<HTMLImageElement> {
  if (!onImageOpen) return {};
  return {
    role: "button",
    tabIndex: 0,
    "aria-label": alt ? `Open image: ${alt}` : "Open image",
    onClick: (e: MouseEvent) => {
      e.stopPropagation();
      onImageOpen(src, alt);
    },
    onKeyDown: (e: KeyboardEvent) => {
      if (e.key !== "Enter" && e.key !== " ") return;
      e.preventDefault();
      e.stopPropagation();
      onImageOpen(src, alt);
    },
  };
}
