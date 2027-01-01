/**
 * A horizontal strip with a hidden scrollbar that shows where it keeps
 * going: the edge cuts through the next button and fades it. A mask on
 * the scroller itself, so the fade works over any capsule colour. The
 * maths lives in `../lib/toolbar-strip`.
 */

import { createEffect, createSignal, on, onCleanup, onMount, type JSX } from "solid-js";

import {
  BASE_GAP,
  fadeEdges,
  fadeMask,
  revealOffset,
  stripLayout,
  type FadeEdges,
} from "../lib/toolbar-strip";

export function FadingScrollRow(props: {
  children: JSX.Element;
  /** A change sends the strip back to its start. */
  resetKey?: string;
}): JSX.Element {
  let scroller!: HTMLDivElement;
  let content!: HTMLDivElement;
  const [fade, setFade] = createSignal<FadeEdges>("none");

  const updateEdges = () =>
    setFade(fadeEdges(scroller.scrollLeft, scroller.scrollWidth, scroller.clientWidth));

  const measure = () => {
    const left = scroller.scrollLeft;
    // Back to the base gap first: a capsule that hugs its buttons would
    // otherwise measure itself at the gap of the previous layout.
    content.style.columnGap = `${BASE_GAP}px`;
    // Unrounded, or the peek drifts.
    const widths = Array.from(content.children, (child) => child.getBoundingClientRect().width);
    const { gap } = stripLayout(widths, scroller.getBoundingClientRect().width);
    content.style.columnGap = `${gap}px`;
    scroller.scrollLeft = left;
    updateEdges();
  };

  // A tap on a cut button brings it into view instead of firing an action
  // that can barely be seen. Capture phase, ahead of Solid's delegated
  // handlers. `detail` is 0 for keyboard and screen reader activation.
  const reveal = (event: MouseEvent) => {
    if (event.detail === 0) return;
    const button = Array.from(content.children).find((child) =>
      child.contains(event.target as Node),
    );
    if (!button) return;
    const strip = scroller.getBoundingClientRect();
    const rect = button.getBoundingClientRect();
    const left = revealOffset(
      rect.left - strip.left + scroller.scrollLeft,
      rect.width,
      scroller.scrollLeft,
      strip.width,
      scroller.scrollWidth - scroller.clientWidth,
    );
    if (left === null) return;
    event.preventDefault();
    event.stopPropagation();
    const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    scroller.scrollTo({ left, behavior: still ? "auto" : "smooth" });
  };

  onMount(() => {
    measure();
    scroller.addEventListener("scroll", updateEdges, { passive: true });
    scroller.addEventListener("click", reveal, true);
    // Next frame: a new gap resizes the observed content, which inside
    // the observer callback raises a "loop limit" error.
    let frame = 0;
    const schedule = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(measure);
    };
    // The content too: buttons changing inside an overflowing strip leave
    // the scroller's own box as it was.
    const observer =
      typeof ResizeObserver === "function" ? new ResizeObserver(schedule) : undefined;
    observer?.observe(scroller);
    observer?.observe(content);
    onCleanup(() => {
      cancelAnimationFrame(frame);
      scroller.removeEventListener("scroll", updateEdges);
      scroller.removeEventListener("click", reveal, true);
      observer?.disconnect();
    });
  });

  createEffect(
    on(
      () => props.resetKey,
      () => {
        scroller.scrollLeft = 0;
        measure();
      },
      { defer: true },
    ),
  );

  return (
    <div
      ref={scroller}
      data-fade={fade()}
      class="min-w-0 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
      // The prefix is for older Android WebViews.
      style={{ "-webkit-mask-image": fadeMask(fade()), "mask-image": fadeMask(fade()) }}
    >
      <div ref={content} class="flex w-max items-center gap-1">
        {props.children}
      </div>
    </div>
  );
}
