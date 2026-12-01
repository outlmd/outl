/**
 * The `/date` popup must never take focus from the textarea it sits
 * under: that textarea's `onBlur` closes the picker and commits the
 * block, so a press anywhere in the popup (not only on a day) that
 * blurs it drops the user out of Insert mid-pick.
 */
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import { DatePickerPopup } from "./DatePickerPopup";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
});

function mount(cursor: () => string = () => "2026-11-18") {
  const onPick = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <DatePickerPopup
        cursor={cursor()}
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
      dialog.children[2]!.firstElementChild!, // a weekday header
      blank!,
      dialog.lastElementChild!, // the key hints
      dialog.querySelector('[data-slug="2026-11-20"]')!,
    ];
    for (const el of targets) {
      expect(press(el).defaultPrevented, el.outerHTML.slice(0, 60)).toBe(true);
    }
  });

  it("announces the cursor's full date as it moves, focus staying in the textarea", () => {
    const [cursor, setCursor] = createSignal("2026-11-18");
    const { dialog } = mount(cursor);
    const status = dialog.querySelector('[role="status"]')!;
    expect(status.getAttribute("aria-live")).toBe("polite");
    expect(status.textContent).toBe("Today, November 18, 2026");
    setCursor("2026-11-25");
    expect(status.textContent).toBe("Wednesday, November 25, 2026");
  });

  it("picks a day on click", () => {
    const { dialog, onPick } = mount();
    dialog.querySelector<HTMLButtonElement>('[data-slug="2026-11-20"]')!.click();
    expect(onPick).toHaveBeenCalledWith("2026-11-20");
  });
});
