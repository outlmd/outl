/**
 * A field row whose value holds a `[[ref]]`: the ref is a link, the rest
 * of the row still edits, and a swipe is neither.
 */

import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { PropertyFieldList } from "./PropertyFieldList";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount(busy = false) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const spies = {
    onEdit: vi.fn(),
    onDelete: vi.fn(),
    onRefClick: vi.fn(),
  };
  dispose = render(
    () => (
      <PropertyFieldList
        properties={[["owner", "[[Ana]]"]]}
        tokens={{ "[[Ana]]": [{ kind: "ref", value: "Ana" }] }}
        busy={busy}
        onAdd={vi.fn()}
        {...spies}
      />
    ),
    host,
  );
  const get = (selector: string) => host.querySelector<HTMLElement>(selector)!;
  return {
    host,
    ...spies,
    ref: get('button[data-outl-ref="Ana"]'),
    key: get('button[aria-label="Edit owner"]'),
    row: get("[data-property-edit]"),
  };
}

/** happy-dom has no `PointerEvent`; a plain event with the fields works. */
function pointer(el: HTMLElement, type: string, clientX: number) {
  const e = new Event(type, { bubbles: true });
  Object.assign(e, { clientX, clientY: 0, pointerId: 1, pointerType: "touch", button: 0 });
  el.dispatchEvent(e);
}

function swipe(el: HTMLElement, distance: number) {
  pointer(el, "pointerdown", 300);
  pointer(el, "pointermove", 300 - distance);
  pointer(el, "pointerup", 300 - distance);
  el.click();
}

describe("PropertyFieldList with a ref in a value", () => {
  it("follows the ref without editing, with no nested button", () => {
    const m = mount();
    expect(m.host.querySelector("button button")).toBeNull();
    m.ref.click();
    expect(m.onRefClick).toHaveBeenCalledWith("Ana");
    expect(m.onEdit).not.toHaveBeenCalled();
  });

  it("edits once from the row and from the key", () => {
    const m = mount();
    m.row.click();
    m.key.click();
    expect(m.onEdit.mock.calls).toEqual([
      ["owner", "[[Ana]]"],
      ["owner", "[[Ana]]"],
    ]);
    expect(m.onRefClick).not.toHaveBeenCalled();
  });

  it("is inert while a write is in flight", () => {
    const m = mount(true);
    m.row.click();
    m.ref.click();
    expect(m.onEdit).not.toHaveBeenCalled();
    expect(m.onRefClick).not.toHaveBeenCalled();
  });

  it("does not turn a swipe into an edit or a navigation", () => {
    const m = mount();
    swipe(m.row, 40);
    swipe(m.ref, 40);
    expect(m.onEdit).not.toHaveBeenCalled();
    expect(m.onRefClick).not.toHaveBeenCalled();
    // The next tap is a tap again.
    m.row.click();
    expect(m.onEdit).toHaveBeenCalledTimes(1);
  });

  it("still deletes on a full swipe", () => {
    const m = mount();
    swipe(m.row, 200);
    expect(m.onDelete).toHaveBeenCalledWith("owner");
    expect(m.onEdit).not.toHaveBeenCalled();
  });
});
