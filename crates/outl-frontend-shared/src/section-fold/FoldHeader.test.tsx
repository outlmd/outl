import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { FoldHeader } from "./FoldHeader";
import { SECTION_FOLD_DEFAULTS, setSectionFolded, type FoldableSection } from "./pref";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  for (const section of Object.keys(SECTION_FOLD_DEFAULTS) as FoldableSection[]) {
    setSectionFolded(section, SECTION_FOLD_DEFAULTS[section], null);
  }
});

function mount(jsx: () => import("solid-js").JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(jsx, host);
  return host;
}

describe("FoldHeader", () => {
  it("the_folded_header_keeps_its_count", () => {
    setSectionFolded("backlinks", true, null);
    const host = mount(() => (
      <FoldHeader section="backlinks" title="Backlinks" count={<>312</>} />
    ));
    expect(host.textContent).toContain("Backlinks · 312");
    expect(host.textContent).toContain("▸");
    expect(host.querySelector("button")?.getAttribute("aria-expanded")).toBe("false");
  });

  it("a_click_toggles_and_aria_expanded_follows", () => {
    const host = mount(() => (
      <FoldHeader section="nested-pages" title="Nested pages" count={<>2</>} />
    ));
    const button = host.querySelector("button") as HTMLButtonElement;
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(host.textContent).toContain("▾");
    button.click();
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(host.textContent).toContain("▸");
    button.click();
    expect(button.getAttribute("aria-expanded")).toBe("true");
  });

  it("on_toggle_replaces_the_default_flip", () => {
    const onToggle = vi.fn();
    const host = mount(() => (
      <FoldHeader section="backlinks" title="Backlinks" count={<>1</>} onToggle={onToggle} />
    ));
    (host.querySelector("button") as HTMLButtonElement).click();
    expect(onToggle).toHaveBeenCalledTimes(1);
    expect(host.querySelector("button")?.getAttribute("aria-expanded")).toBe("true");
  });

  it("children_render_outside_the_toggle_button", () => {
    const host = mount(() => (
      <FoldHeader section="backlinks" title="Backlinks" count={<>1</>}>
        <span data-testid="extra">filter</span>
      </FoldHeader>
    ));
    const extra = host.querySelector("[data-testid=extra]") as HTMLElement;
    expect(extra).not.toBeNull();
    expect(host.querySelector("button")?.contains(extra)).toBe(false);
    expect(host.querySelector("header")?.contains(extra)).toBe(true);
  });

  it("button_class_and_attrs_reach_the_button", () => {
    const host = mount(() => (
      <FoldHeader
        section="backlinks"
        title="Backlinks"
        count={<>1</>}
        class="mt-3"
        sizeClass="text-chrome-secondary"
        buttonClass="min-h-11"
        buttonAttrs={{ "data-outl-header-stop": "" }}
      />
    ));
    const button = host.querySelector("button") as HTMLButtonElement;
    expect(button.className).toContain("min-h-11");
    expect(button.className).toContain("text-chrome-secondary");
    expect(button.className).not.toContain("text-xs");
    expect(button.hasAttribute("data-outl-header-stop")).toBe(true);
    expect(button.getAttribute("data-section-fold")).toBe("backlinks");
    expect(host.querySelector("header")?.className).toContain("mt-3");
  });
});
