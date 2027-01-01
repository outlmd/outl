/**
 * A horizontal strip with a hidden scrollbar that shows where it keeps
 * going: the edge cuts through the next button, fades it and marks it
 * with a chevron. A mask on the scroller itself, so the fade works over
 * any capsule colour. The maths lives in `../lib/toolbar-strip`.
 */

import { createEffect, createSignal, on, onCleanup, onMount, Show, type JSX } from "solid-js";

import { fadeEdges, stripLayout, type FadeEdges } from "../lib/toolbar-strip";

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
    // Unrounded, or the cut drifts off the button centre.
    const widths = Array.from(content.children, (child) => child.getBoundingClientRect().width);
    const { overflows, gap, cut } = stripLayout(widths, scroller.getBoundingClientRect().width);
    content.style.columnGap = `${gap}px`;
    scroller.style.scrollSnapType = overflows ? "x mandatory" : "";
    if (cut > 0) scroller.parentElement!.style.setProperty("--strip-cut", `${cut}px`);
    else scroller.parentElement!.style.removeProperty("--strip-cut");
    updateEdges();
  };

  onMount(() => {
    measure();
    scroller.addEventListener("scroll", updateEdges, { passive: true });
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
    <div class="relative min-w-0">
      <div
        ref={scroller}
        data-fade={fade()}
        class="min-w-0 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
      >
        <div ref={content} class="flex w-max items-center gap-1 *:snap-start">
          {props.children}
        </div>
      </div>
      <Show when={fade() === "start" || fade() === "both"}>
        <Chevron side="start" />
      </Show>
      <Show when={fade() === "end" || fade() === "both"}>
        <Chevron side="end" />
      </Show>
    </div>
  );
}

/** Sits in the hidden half of the edge button and lets taps through. */
function Chevron(props: { side: "start" | "end" }): JSX.Element {
  return (
    <span
      aria-hidden="true"
      data-chevron={props.side}
      class="pointer-events-none absolute inset-y-0 flex w-(--strip-cut,20px) items-center justify-center text-(--color-outl-fg-dim)"
      classList={{ "left-0": props.side === "start", "right-0": props.side === "end" }}
    >
      <svg
        width="12"
        height="12"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="3"
        stroke-linecap="round"
        stroke-linejoin="round"
      >
        <path d={props.side === "start" ? "M15 5l-7 7 7 7" : "M9 5l7 7-7 7"} />
      </svg>
    </span>
  );
}
