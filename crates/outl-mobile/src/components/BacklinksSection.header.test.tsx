import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BacklinkFilter } from "@outl/shared/api/backlinks";

import { BacklinksHeader } from "./BacklinksSection.header";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

const filter: BacklinkFilter = {
  clauses: [
    { facet: { kind: "page", slug: "ops", label: "Ops", page_id: null }, exclude: false },
    { facet: { kind: "text", query: "deploy" }, exclude: true },
  ],
};

function mount(over: Partial<Parameters<typeof BacklinksHeader>[0]> = {}) {
  const props = {
    shown: 3,
    total: 12,
    filter: { clauses: [] } as BacklinkFilter,
    order: "newest" as const,
    run: (fn: () => void | Promise<void>) => Promise.resolve(fn()),
    busy: () => false,
    onToggleOrder: vi.fn(),
    onRemoveClause: vi.fn(),
    ...over,
  };
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <BacklinksHeader {...props} />, host);
  return { host, props };
}

describe("mobile backlinks header", () => {
  it("an_unfiltered_header_reads_linked_from_n_and_draws_no_chips", () => {
    const { host } = mount();
    expect(host.textContent).toContain("Linked from 3");
    expect(host.textContent).not.toContain("of 12");
    expect(host.querySelector("[data-backlink-chip]")).toBeNull();
  });

  it("a_filtered_header_reads_n_of_m_and_draws_the_chips_on_their_own_row", () => {
    const { host } = mount({ filter });
    expect(host.textContent).toContain("Linked from 3 of 12");
    expect(host.querySelectorAll("[data-backlink-chip]").length).toBe(2);
    const row1 = host.querySelector("header > div:first-child");
    expect(row1?.querySelector("[data-backlink-chip]")).toBeNull();
  });

  it("the_cross_keeps_a_44px_hit_area_without_growing_the_chip", () => {
    const { host } = mount({ filter });
    const x = host.querySelector<HTMLElement>("[data-chip-remove]")!;
    expect(x.className).toContain("after:absolute");
    // Fixed 44 px square centred on the glyph: insets scale with the text.
    expect(x.className).toContain("after:h-11");
    expect(x.className).toContain("after:w-11");
    expect(x.className).toContain("after:-translate-x-1/2");
    expect(x.className).not.toContain("after:-inset");
    expect(x.className).toContain("relative");
    expect(x.className).not.toContain("min-h-11");
  });

  it("a_cross_removes_through_the_one_write_guard", async () => {
    const run = vi.fn((fn: () => void | Promise<void>) => Promise.resolve(fn()));
    const { host, props } = mount({ filter, run });
    host.querySelectorAll<HTMLButtonElement>("[data-chip-remove]")[1].click();
    expect(run).toHaveBeenCalledTimes(1);
    expect(props.onRemoveClause).toHaveBeenCalledWith(1);
  });

  it("the_crosses_are_disabled_while_a_write_is_in_flight", () => {
    const { host } = mount({ filter, busy: () => true });
    for (const x of host.querySelectorAll<HTMLButtonElement>("[data-chip-remove]")) {
      expect(x.disabled).toBe(true);
    }
  });

  it("the_order_toggle_goes_through_the_guard_too", () => {
    const run = vi.fn((fn: () => void | Promise<void>) => Promise.resolve(fn()));
    const { host, props } = mount({ run });
    expect(host.textContent).toContain("Newest");
    host.querySelector<HTMLButtonElement>("[data-backlinks-order]")!.click();
    expect(run).toHaveBeenCalledTimes(1);
    expect(props.onToggleOrder).toHaveBeenCalledTimes(1);
  });
});
