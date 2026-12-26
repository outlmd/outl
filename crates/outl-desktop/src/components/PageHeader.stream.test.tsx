/**
 * Every day of the journal stream reads as a full page: the same `<h1>`
 * typography as the single page, today included, and older days differ
 * only by having no actions.
 */
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { PageMeta } from "@outl/shared/api/types";

import { setAppState } from "../lib/store";
import { PageHeader } from "./PageHeader";
import { StreamDay } from "./StreamDay";

let dispose: (() => void) | undefined;

const TODAY = "2026-12-06";
const meta = (slug: string): PageMeta => ({ id: slug, slug, title: slug, kind: "journal" }) as PageMeta;

function mount(extra: { page?: PageMeta; readOnly?: boolean; placement?: "pinned" | "first" | "next" }) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(
    () => (
      <PageHeader
        focus={() => null}
        pageCrumbLabel={() => ""}
        onAttachFile={vi.fn()}
        onRefClick={vi.fn()}
        onTagClick={vi.fn()}
        onLinkClick={vi.fn()}
        onSetPageProperty={vi.fn()}
        onRenamed={vi.fn()}
        {...extra}
      />
    ),
    host,
  );
  return host;
}

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setAppState({ page: null });
});

describe("PageHeader in the journal stream", () => {
  it("an_unfocused_day_has_the_same_title_element_as_the_focused_one_and_no_actions", () => {
    setAppState({ page: meta(TODAY), todaySlug: TODAY });
    const focused = mount({ placement: "first" });
    const focusedH1 = focused.querySelector("h1")!;
    expect(focusedH1.textContent).toContain("Today");
    expect(focused.querySelector('[aria-label="Page history"]')).not.toBeNull();
    dispose?.();
    document.body.innerHTML = "";

    const older = mount({ page: meta("2026-12-05"), readOnly: true, placement: "next" });
    const olderH1 = older.querySelector("h1")!;
    expect(olderH1.className).toBe(focusedH1.className);
    expect(olderH1.textContent).toContain("Yesterday");
    expect(olderH1.textContent).toContain("December 5, 2026");
    expect(older.textContent).toContain("2026-12-05");
    expect(older.querySelector('[aria-label="Page history"]')).toBeNull();
    expect(older.querySelector('[aria-label="Attach a file"]')).toBeNull();
  });

  it("today_in_the_stream_renders_the_same_header_as_the_pinned_page", () => {
    setAppState({ page: meta(TODAY), todaySlug: TODAY });
    const pinned = mount({ placement: "pinned" });
    const pinnedH1 = pinned.querySelector("h1")!.outerHTML;
    const pinnedEyebrow = pinned.querySelector("header > div > div")!.textContent;
    dispose?.();
    document.body.innerHTML = "";

    const inline = mount({ placement: "first" });
    expect(inline.querySelector("h1")!.outerHTML).toBe(pinnedH1);
    expect(inline.querySelector("header > div > div")!.textContent).toBe(pinnedEyebrow);
  });

  it("the_pinned_unit_is_the_meta_line_and_title_inside_the_day_section_and_not_the_property_band", () => {
    setAppState({ page: meta(TODAY), todaySlug: TODAY, pageProperties: [["icon", "x"]] as never });
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(
      () => (
        <StreamDay slug={TODAY} focused first hiddenRows={0} onShowMore={vi.fn()} header={
          <PageHeader
            focus={() => null}
            pageCrumbLabel={() => ""}
            onAttachFile={vi.fn()}
            onRefClick={vi.fn()}
            onTagClick={vi.fn()}
            onLinkClick={vi.fn()}
            onSetPageProperty={vi.fn()}
            onRenamed={vi.fn()}
            placement="first"
          />
        }>
          <div data-row />
        </StreamDay>
      ),
      host,
    );
    const section = host.querySelector<HTMLElement>("[data-stream-section]")!;
    const unit = section.querySelector<HTMLElement>("[data-stream-pin]")!;
    expect(unit.classList.contains("outl-stream-pin")).toBe(true);
    // Sticky is bounded by the containing block: only box-less wrappers may sit between.
    let box: HTMLElement | null = unit.parentElement;
    while (box && getComputedStyleDisplay(box) === "contents") box = box.parentElement;
    expect(box).toBe(section);
    expect(unit.querySelector("h1")).not.toBeNull();
    expect(unit.textContent).toContain("2026-12-06");
    // The property band and the rows are siblings of the unit, never inside it.
    expect(unit.querySelector("[data-row]")).toBeNull();
    expect(unit.contains(section.querySelector("[data-row]"))).toBe(false);
  });

  it("only_a_stream_header_carries_the_property_band", () => {
    setAppState({ page: meta(TODAY), todaySlug: TODAY });
    const inline = mount({ placement: "first" });
    expect(inline.querySelector("[data-page-property-band]")).not.toBeNull();
    dispose?.();
    document.body.innerHTML = "";

    const pinned = mount({ placement: "pinned" });
    expect(pinned.querySelector("[data-page-property-band]")).toBeNull();
  });

  it("the_single_page_header_has_no_pinned_unit", () => {
    setAppState({ page: meta(TODAY), todaySlug: TODAY });
    const host = mount({ placement: "pinned" });
    expect(host.querySelector("[data-stream-pin]")).toBeNull();
    expect(host.querySelector(".outl-stream-pin")).toBeNull();
  });
});

/** jsdom has no stylesheet here: `contents` is declared as a class on the wrappers. */
function getComputedStyleDisplay(el: HTMLElement): string {
  return el.classList.contains("contents") ? "contents" : "block";
}
