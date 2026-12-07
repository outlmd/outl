import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";

import type { Backlink, NamespaceChild } from "../api/types";
import {
  SECTION_FOLD_DEFAULTS,
  setSectionFolded,
  type FoldableSection,
} from "../section-fold";
import { NamespaceMentions, NestedPages } from "./NestedPages";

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

const child = (slug: string): NamespaceChild =>
  ({
    page: { id: slug, slug, title: slug, kind: "page", icon: null },
    label: slug,
    depth: 1,
  }) as unknown as NamespaceChild;

const mention = (text: string): Backlink =>
  ({
    block_id: text,
    source_page: { id: "p", slug: "src", title: "Src", kind: "page" },
    source_block: { id: text, text },
  }) as unknown as Backlink;

describe("NestedPages fold", () => {
  it("nested_pages_fold_and_the_fold_survives_a_remount", () => {
    const view = () => (
      <NestedPages children={[child("os-linux"), child("os-mac")]} onOpen={() => {}} />
    );
    const host = mount(view);
    expect(host.querySelectorAll("li").length).toBe(2);
    (host.querySelector("[data-section-fold=nested-pages]") as HTMLButtonElement).click();
    expect(host.querySelectorAll("li").length).toBe(0);
    expect(host.textContent).toContain("Nested pages · 2");

    dispose?.();
    document.body.innerHTML = "";
    const again = mount(view);
    expect(again.querySelectorAll("li").length).toBe(0);
    expect(again.textContent).toContain("Nested pages · 2");
  });

  it("mentions_start_folded_and_open_on_click", () => {
    const host = mount(() => (
      <NamespaceMentions backlinks={[mention("hello")]} total={1} onOpen={() => {}} />
    ));
    expect(host.querySelectorAll("li").length).toBe(0);
    expect(host.textContent).toContain("Mentions under this namespace · 1");
    (host.querySelector("[data-section-fold=namespace-mentions]") as HTMLButtonElement).click();
    expect(host.querySelectorAll("li").length).toBe(1);
  });

  it("an_empty_section_still_renders_nothing", () => {
    const host = mount(() => (
      <>
        <NestedPages children={[]} onOpen={() => {}} />
        <NamespaceMentions backlinks={[]} total={0} onOpen={() => {}} />
      </>
    ));
    expect(host.querySelector("section")).toBeNull();
  });

  it("header_class_reaches_the_toggle", () => {
    const host = mount(() => (
      <>
        <NestedPages children={[child("a")]} onOpen={() => {}} headerClass="min-h-11" />
        <NamespaceMentions
          backlinks={[mention("x")]}
          total={1}
          onOpen={() => {}}
          headerClass="min-h-11"
        />
      </>
    ));
    const buttons = host.querySelectorAll("[data-section-fold]");
    expect(buttons.length).toBe(2);
    for (const b of buttons) expect(b.className).toContain("min-h-11");
  });
});
