/** `<PropertyEditor />` chips whose value holds a `[[ref]]`. */

import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { PropertyEditor } from "./PropertyEditor";

vi.mock("../lib/api", () => ({
  knownPropertyKeys: () => Promise.resolve([]),
}));
vi.mock("@outl/shared/api/commands", () => ({
  searchPages: () => Promise.resolve([]),
}));

let dispose: (() => void) | undefined;
let host: HTMLElement;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("a chip whose value holds a ref", () => {
  const value = "[[Ana]]";
  const tokens = { [value]: [{ kind: "ref" as const, value: "Ana" }] };

  it("links the ref, edits from the rest and nests no button", () => {
    const onRefClick = vi.fn();
    host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(() => (
      <PropertyEditor
        properties={[["owner", value]]}
        tokens={tokens}
        onRefClick={onRefClick}
        onCommit={vi.fn()}
      />
    ), host);
    expect(host.querySelector("button button")).toBeNull();
    const editing = () => host.querySelector('input[aria-label="owner value"]');

    const ref = host.querySelector<HTMLButtonElement>('button[data-outl-ref="Ana"]')!;
    ref.click();
    expect(onRefClick).toHaveBeenCalledWith("Ana");
    expect(editing()).toBeNull();

    host.querySelector<HTMLElement>('[aria-label="Edit property owner"]')!.click();
    expect(editing()).not.toBeNull();
    expect(onRefClick).toHaveBeenCalledTimes(1);
  });
});
