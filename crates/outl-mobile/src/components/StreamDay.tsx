import { Show, onCleanup, type JSX } from "solid-js";

import { journalHeading } from "@outl/shared/journal";

/**
 * One day of the journal stream: its heading, its body (live or preview)
 * and, when the preview was capped, the "Show N more" door.
 *
 * The heading is what names the day under the reader's eyes. Scrolling
 * never moves focus, so this is also how the user knows which day a tap
 * would write to (`data-focused`). It carries `data-stream-day`, the hook
 * the heading observer looks for.
 *
 * The heading is also pinned: `.outl-stream-pin` is `position: sticky` and a
 * direct child of its own section, so the section bounds the stick and the
 * next day's heading pushes this one up. The scroller (`<main>`) already
 * starts below the journal header and the week strip, so `top: 0` is "just
 * below the app's chrome". Scrolling TO a day targets the section, not this
 * heading: a pinned heading is already where it is.
 */
export function StreamDay(props: {
  slug: string;
  todaySlug: string | null;
  focused: boolean;
  /** Rows the preview left out. `0` for a live or short day. */
  hiddenRows: number;
  onShowMore: () => void;
  /** Heading observer hooks; the stream owns the observer. */
  observe?: (el: HTMLElement) => void;
  unobserve?: (el: HTMLElement) => void;
  children: JSX.Element;
}): JSX.Element {
  const heading = () => journalHeading(props.slug, props.todaySlug);
  return (
    <section
      data-stream-section={props.slug}
      class="border-t border-(--color-outl-border)/40 pt-8 pb-6 first:border-t-0 first:pt-0"
    >
      <h2
        ref={(el) => {
          props.observe?.(el);
          onCleanup(() => props.unobserve?.(el));
        }}
        data-stream-day={props.slug}
        data-stream-pin=""
        data-focused={props.focused ? "true" : undefined}
        aria-current={props.focused ? "date" : undefined}
        class="outl-stream-pin px-4 pb-3 text-center text-(--color-outl-fg)"
      >
        {/* Same type as `JournalHeader`'s title and date line: reaching the
            end of one day reads as arriving on the next page, not a label. */}
        <span
          data-stream-title
          class="block text-body font-semibold leading-tight tracking-tight"
          classList={{ "text-(--color-outl-accent)": heading()?.title === "Today" }}
        >
          {heading()?.title ?? props.slug}
        </span>
        <span data-stream-date class="mt-0.5 block text-caption1 text-(--color-outl-fg-dim) tabular-nums">
          {heading()?.date ?? "\u00a0"}
        </span>
      </h2>
      {props.children}
      <Show when={props.hiddenRows > 0 && !props.focused}>
        <button
          type="button"
          onClick={() => props.onShowMore()}
          class="mt-1 ml-4 py-2 text-footnote text-(--color-outl-fg-dim) active:opacity-60"
        >
          Show {props.hiddenRows} more
        </button>
      </Show>
    </section>
  );
}
