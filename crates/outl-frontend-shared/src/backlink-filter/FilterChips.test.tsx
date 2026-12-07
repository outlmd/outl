import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BacklinkFilter } from "../api/backlinks";
import { FilterChips } from "./FilterChips";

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

function mount(jsx: () => import("solid-js").JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(jsx, host);
  return host;
}

describe("FilterChips", () => {
  it("one_chip_per_clause_and_exclude_reads_not", () => {
    const host = mount(() => <FilterChips filter={() => filter} onRemove={() => {}} />);
    const chips = host.querySelectorAll("[data-backlink-chip]");
    expect(chips.length).toBe(2);
    expect(chips[0].textContent).toContain("Ops");
    expect(chips[0].hasAttribute("data-exclude")).toBe(false);
    expect(chips[1].textContent).toContain('not "deploy"');
    expect(chips[1].hasAttribute("data-exclude")).toBe(true);
  });

  it("the_cross_removes_by_index_and_is_labelled", () => {
    const onRemove = vi.fn();
    const host = mount(() => <FilterChips filter={() => filter} onRemove={onRemove} />);
    const xs = host.querySelectorAll<HTMLButtonElement>("[data-chip-remove]");
    expect(xs[1].getAttribute("aria-label")).toBe('Remove filter "deploy"');
    xs[1].click();
    expect(onRemove).toHaveBeenCalledWith(1);
  });

  it("remove_class_and_attrs_land_on_the_cross", () => {
    const host = mount(() => (
      <FilterChips
        filter={() => filter}
        onRemove={() => {}}
        removeClass="after:absolute"
        removeAttrs={{ "data-backlinks-stop": "" }}
      />
    ));
    const x = host.querySelector("[data-chip-remove]") as HTMLElement;
    expect(x.className).toContain("after:absolute");
    expect(x.hasAttribute("data-backlinks-stop")).toBe(true);
  });

  it("disabled_disables_every_cross", () => {
    const host = mount(() => (
      <FilterChips filter={() => filter} onRemove={() => {}} disabled={() => true} />
    ));
    for (const x of host.querySelectorAll<HTMLButtonElement>("[data-chip-remove]")) {
      expect(x.disabled).toBe(true);
    }
  });

  it("chip_classes_use_only_outl_tokens", () => {
    const host = mount(() => <FilterChips filter={() => filter} onRemove={() => {}} />);
    const classes = [...host.querySelectorAll("[data-backlink-chip]")].flatMap((c) =>
      c.className.split(/\s+/),
    );
    for (const c of classes) {
      expect(c).not.toMatch(/selected/);
      expect(c).not.toMatch(/#[0-9a-f]{3,8}/i);
      for (const m of c.matchAll(/--color-[a-z-]+/g)) expect(m[0]).toMatch(/^--color-outl-/);
    }
  });
});
