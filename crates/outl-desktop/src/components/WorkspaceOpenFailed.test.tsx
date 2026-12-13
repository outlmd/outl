/**
 * The screen a failed boot open lands on (#717). It is dumb on purpose:
 * props in, callbacks out. What these pin is that the user can read the
 * path and the reason, that both ways out are real controls, and that
 * nothing can be pressed twice while a call is in flight.
 */

import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

import {
  OPEN_FAILED_CHOOSE_LABEL,
  OPEN_FAILED_HEADING,
  OPEN_FAILED_RETRY_LABEL,
} from "@outl/shared/boot";

import { WorkspaceOpenFailed } from "./WorkspaceOpenFailed";

const failure = {
  path: "C:\\Users\\a\\outl",
  reason: "Access is denied. (os error 5)",
};

let dispose: (() => void) | undefined;

function mount(over: { busy?: boolean; pickError?: string | null } = {}) {
  const onRetry = vi.fn();
  const onChoose = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <WorkspaceOpenFailed
        failure={failure}
        busy={over.busy ?? false}
        pickError={over.pickError ?? null}
        onRetry={onRetry}
        onChoose={onChoose}
      />
    ),
    host,
  );
  const button = (label: string) =>
    [...host.querySelectorAll("button")].find(
      (b) => b.textContent?.trim() === label,
    ) as HTMLButtonElement;
  return { host, onRetry, onChoose, button };
}

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("WorkspaceOpenFailed", () => {
  /**
   * A folder picked through "Choose another folder" that also fails is a
   * second, separate fact. Folding its reason into `failure` showed the
   * old path above the new folder's error, as if the old one were denied.
   */
  it("shows a failed pick apart from the boot failure, keeping both", () => {
    const pick = "open workspace at D:\\new: Access is denied.";
    const { host } = mount({ pickError: pick });
    expect(host.textContent).toContain(failure.path);
    expect(host.textContent).toContain(failure.reason);
    expect(host.textContent).toContain(pick);
  });

  it("shows no pick line when nothing was picked", () => {
    const { host } = mount();
    expect(host.querySelector("[data-pick-error]")).toBeNull();
  });

  it("shows the heading, the path and the reason verbatim", () => {
    const { host } = mount();
    expect(host.textContent).toContain(OPEN_FAILED_HEADING);
    expect(host.textContent).toContain(failure.path);
    expect(host.textContent).toContain(failure.reason);
  });

  it("fires the retry callback", () => {
    const { button, onRetry, onChoose } = mount();
    button(OPEN_FAILED_RETRY_LABEL).click();
    expect(onRetry).toHaveBeenCalledTimes(1);
    expect(onChoose).not.toHaveBeenCalled();
  });

  it("fires the choose-another-folder callback", () => {
    const { button, onRetry, onChoose } = mount();
    button(OPEN_FAILED_CHOOSE_LABEL).click();
    expect(onChoose).toHaveBeenCalledTimes(1);
    expect(onRetry).not.toHaveBeenCalled();
  });

  it("disables both buttons while a call is in flight", () => {
    const { button, onRetry, onChoose } = mount({ busy: true });
    expect(button(OPEN_FAILED_RETRY_LABEL).disabled).toBe(true);
    expect(button(OPEN_FAILED_CHOOSE_LABEL).disabled).toBe(true);
    button(OPEN_FAILED_RETRY_LABEL).click();
    button(OPEN_FAILED_CHOOSE_LABEL).click();
    expect(onRetry).not.toHaveBeenCalled();
    expect(onChoose).not.toHaveBeenCalled();
  });
});
