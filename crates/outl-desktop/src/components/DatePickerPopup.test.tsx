/**
 * The `/date` popup must never take focus from the textarea it sits
 * under: that textarea's `onBlur` closes the picker and commits the
 * block, so a press anywhere in the popup (not only on a day) that
 * blurs it drops the user out of Insert mid-pick.
 */
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { DatePickerPopup } from "./DatePickerPopup";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
});

function mount() {
  const onPick = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <DatePickerPopup
        cursor="2026-11-18"
        todaySlug="2026-11-18"
        weekStart="monday"
        onPick={onPick}
      />
    ),
    host,
  );
  return { onPick, dialog: host.querySelector<HTMLElement>('[role="dialog"]')! };
}

function press(el: Element): MouseEvent {
  const e = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
  el.dispatchEvent(e);
  return e;
}

describe("DatePickerPopup", () => {
  it("keeps focus in the textarea on a press anywhere in the popup", () => {
    const { dialog } = mount();
    const blank = dialog.querySelector('[aria-hidden="true"]');
    expect(blank, "November 2026 starts on a Sunday, so a Monday-first grid has blanks").not.toBeNull();
    const targets = [
      dialog, // the gap between cells and the padding land here
      dialog.firstElementChild!, // the month label
      dialog.children[1]!.firstElementChild!, // a weekday header
      blank!,
      dialog.lastElementChild!, // the key hints
      dialog.querySelector('[data-slug="2026-11-20"]')!,
    ];
    for (const el of targets) {
      expect(press(el).defaultPrevented, el.outerHTML.slice(0, 60)).toBe(true);
    }
  });

  it("picks a day on click", () => {
    const { dialog, onPick } = mount();
    dialog.querySelector<HTMLButtonElement>('[data-slug="2026-11-20"]')!.click();
    expect(onPick).toHaveBeenCalledWith("2026-11-20");
  });
});
