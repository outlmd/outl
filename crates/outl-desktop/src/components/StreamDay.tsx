import { Show, type JSX } from "solid-js";

/**
 * One day of the journal stream, laid out as a page: its page header, its
 * body (live or preview) and, when the preview was capped, the "Show N more"
 * door.
 *
 * The header is the real `<PageHeader />` (read-only unless the day is
 * focused), so reaching the end of one day and seeing the next reads as
 * arriving on another page. Scrolling never moves focus, so the header is
 * also how the user knows which day a key would write to (`data-focused`).
 * Its wrapper carries `data-stream-day`. The wrapper is `display: contents`
 * on purpose: the header's pinned unit (`.outl-stream-pin`) is `position:
 * sticky`, and sticky is bounded by its containing block, which has to be
 * this section (a wrapper holding only the header would leave it no room to
 * stick). So the wrapper has no box and nothing scrolls to it; the section
 * (`data-stream-section`) is what `ensureFocusedVisible` and
 * `scrollToFocusedDay` bring to the top. The header's own top room lives on
 * the section, the pinned unit carries only the capsule clearance, so the
 * flow is the same height it was before the pin.
 */
export function StreamDay(props: {
  slug: string;
  focused: boolean;
  /** The first day has no rule above it; every later one starts a page. */
  first: boolean;
  /** Rows the preview left out. `0` for a live or short day. */
  hiddenRows: number;
  onShowMore: () => void;
  header: JSX.Element;
  children: JSX.Element;
}) {
  return (
    <section
      data-stream-section={props.slug}
      class={props.first ? "pt-5 pb-6" : "border-t border-(--color-outl-fg)/10 pt-1 pb-6"}
    >
      <div
        class="contents"
        data-stream-day={props.slug}
        data-focused={props.focused ? "true" : undefined}
        aria-current={props.focused ? "date" : undefined}
      >
        {props.header}
      </div>
      {props.children}
      <Show when={props.hiddenRows > 0 && !props.focused}>
        <button
          type="button"
          onClick={() => props.onShowMore()}
          class="mt-1 ml-[18px] text-chrome-secondary text-(--color-outl-fg-dim) opacity-70 hover:opacity-100"
        >
          Show {props.hiddenRows} more
        </button>
      </Show>
    </section>
  );
}
