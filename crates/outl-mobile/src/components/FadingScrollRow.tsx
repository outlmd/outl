/**
 * A horizontal strip with a hidden scrollbar that fades whichever edge
 * still has content behind it. A mask on the scroller itself, so nothing
 * sits on top of the buttons and the fade works over any capsule colour.
 */

import { createSignal, onCleanup, onMount, type JSX } from "solid-js";

export type FadeEdges = "none" | "start" | "end" | "both";

/** Which sides hide content. The 1px slack absorbs fractional scroll
 *  positions on scaled screens. */
export function fadeEdges(
  scrollLeft: number,
  scrollWidth: number,
  clientWidth: number,
): FadeEdges {
  const start = scrollLeft > 1;
  const end = scrollWidth - clientWidth - scrollLeft > 1;
  if (start && end) return "both";
  if (start) return "start";
  return end ? "end" : "none";
}

export function FadingScrollRow(props: { children: JSX.Element }): JSX.Element {
  let scroller!: HTMLDivElement;
  let content!: HTMLDivElement;
  const [fade, setFade] = createSignal<FadeEdges>("none");

  onMount(() => {
    const measure = () =>
      setFade(fadeEdges(scroller.scrollLeft, scroller.scrollWidth, scroller.clientWidth));
    measure();
    scroller.addEventListener("scroll", measure, { passive: true });
    // The content too: buttons changing inside an overflowing strip leave
    // the scroller's own box as it was.
    const observer =
      typeof ResizeObserver === "function" ? new ResizeObserver(measure) : undefined;
    observer?.observe(scroller);
    observer?.observe(content);
    onCleanup(() => {
      scroller.removeEventListener("scroll", measure);
      observer?.disconnect();
    });
  });

  return (
    <div
      ref={scroller}
      data-fade={fade()}
      class="min-w-0 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
    >
      <div ref={content} class="flex w-max items-center gap-1">
        {props.children}
      </div>
    </div>
  );
}
