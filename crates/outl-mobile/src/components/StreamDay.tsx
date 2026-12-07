import { Show, onCleanup, type JSX } from "solid-js";

import { journalHeading } from "@outl/shared/journal";

/**
 * One day of the journal stream: its body (live or preview) and, when the
 * preview was capped, the "Show N more" door.
 *
 * No heading. A title and date line per day cost a sixth of the phone's
 * screen on every day, and the journal header already says the same thing:
 * it names the day whose section covers the top of the scroller
 * (`streamReading`), so the header is the heading. The day's name stays
 * here only for assistive tech (`aria-label`), and a hairline separates
 * one day from the next.
 *
 * The section carries `data-stream-day`, the hook the day observer looks
 * for, and `data-focused` / `aria-current` on the one day a tap would
 * write to.
 */
export function StreamDay(props: {
  slug: string;
  todaySlug: string | null;
  focused: boolean;
  /** Rows the preview left out. `0` for a live or short day. */
  hiddenRows: number;
  onShowMore: () => void;
  /** Day observer hooks; the stream owns the observer. */
  observe?: (el: HTMLElement) => void;
  unobserve?: (el: HTMLElement) => void;
  children: JSX.Element;
}): JSX.Element {
  const label = () => {
    const h = journalHeading(props.slug, props.todaySlug);
    return h ? `${h.title}, ${h.date}` : props.slug;
  };
  return (
    <section
      ref={(el) => {
        props.observe?.(el);
        onCleanup(() => props.unobserve?.(el));
      }}
      data-stream-section={props.slug}
      data-stream-day={props.slug}
      data-focused={props.focused ? "true" : undefined}
      aria-current={props.focused ? "date" : undefined}
      aria-label={label()}
      class="border-t border-(--color-outl-border)/40 pt-3 pb-4 first-of-type:border-t-0 first-of-type:pt-0"
    >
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
