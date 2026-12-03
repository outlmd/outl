/**
 * The page title is the rename door, and the long-press is still page
 * properties. Two gestures on one element, so what these pin is the
 * split rather than either half.
 *
 * The sharp edge is the click a completed hold leaves behind: let it
 * through and the rename sheet opens on top of the properties sheet the
 * hold just opened. The recogniser eats it in the capture phase
 * (`lib/long-press.ts` → `bind()`), so the title's own handler never
 * sees it; these run the real recogniser to prove it.
 *
 * A journal is exempt on both counts: its tap is already "back to
 * today", and its slug is its date, so it must never be renameable.
 */

import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../lib/haptics", () => ({ haptic: () => {} }));

import { createLongPress } from "../lib/long-press";
import { JournalChrome } from "./JournalChrome";

let dispose: (() => void) | undefined;

const noop = () => {};

function pageView(kind: "page" | "journal", title = "Reading list") {
  return {
    page: { id: "p1", slug: kind === "journal" ? "2026-11-23" : "reading-list", title, kind },
  };
}

interface MountOpts {
  view?: ReturnType<typeof pageView> | null;
}

function mount(opts: MountOpts = {}) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const onRenameTitle = vi.fn();
  const onJumpToday = vi.fn();
  const onHold = vi.fn();
  const lp = createLongPress({ onLongPress: onHold });
  dispose = render(
    () => (
      <JournalChrome
        view={(opts.view === undefined ? pageView("page") : opts.view) as never}
        online
        peers={[]}
        syncing={false}
        refreshing={false}
        todaySlug="2026-11-23"
        toolbarButtons={[]}
        titleLongPress={lp}
        onJumpToday={onJumpToday}
        onPrevDay={noop}
        onNextDay={noop}
        onFoldAll={noop}
        onUnfoldAll={noop}
        onRefresh={noop}
        onRunToolbarButton={noop}
        onOpenPlugins={noop}
        onOpenDevices={noop}
        onOpenSettings={noop}
        onRenameTitle={onRenameTitle}
      />
    ),
    host,
  );
  return { host, onRenameTitle, onJumpToday, onHold };
}

/** The title region: the element carrying both gestures. */
function titleRegion(host: HTMLElement): HTMLElement {
  const h1 = host.querySelector("h1");
  if (!h1) throw new Error("no title rendered");
  const region = h1.closest("[data-outl-title]");
  if (!region) throw new Error("the title region is not marked");
  return region as HTMLElement;
}

beforeEach(() => vi.useFakeTimers());

afterEach(() => {
  vi.useRealTimers();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("JournalChrome: tapping a page title", () => {
  it("opens the rename flow", () => {
    const { host, onRenameTitle } = mount();
    titleRegion(host).click();

    expect(onRenameTitle).toHaveBeenCalledTimes(1);
  });

  /** The hold already opened the properties sheet; the click it produced
   *  must not then open the rename sheet over it. */
  it("swallows the click a completed hold produced", () => {
    const { host, onRenameTitle, onHold } = mount();
    const region = titleRegion(host);
    region.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    vi.advanceTimersByTime(500);
    region.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
    region.click();

    expect(onHold).toHaveBeenCalledTimes(1);
    expect(onRenameTitle).not.toHaveBeenCalled();
  });

  it("swallows it before a journal's own tap sees it too", () => {
    const { host, onJumpToday } = mount({ view: pageView("journal") });
    const region = titleRegion(host);
    region.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    vi.advanceTimersByTime(500);
    region.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
    (host.querySelector("h1") as HTMLElement).click();

    expect(onJumpToday).not.toHaveBeenCalled();
  });

  it("refuses the system callout over the title", () => {
    const { host } = mount();
    const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    titleRegion(host).dispatchEvent(e);
    expect(e.defaultPrevented).toBe(true);
  });

  it("advertises the gesture with a glyph beside the title", () => {
    const { host } = mount();
    expect(titleRegion(host).querySelector("[data-outl-rename-hint]")).not.toBeNull();
  });

  /**
   * The title block is two 11-17px lines, so its own box is under the
   * 44pt floor. `py-1` grows the hit box and `-my-1` takes that padding
   * back out of the grid row, so the header does not get taller and the
   * title does not move. Deleting either half breaks one of those.
   */
  it("reaches 44pt without making the header taller", () => {
    const { host } = mount();
    const cls = titleRegion(host).className;

    expect(cls).toMatch(/(^|\s)py-1(\s|$)/);
    expect(cls).toMatch(/(^|\s)-my-1(\s|$)/);
  });
});

describe("JournalChrome: a journal title is not a rename door", () => {
  it("keeps its own tap and never renames", () => {
    const { host, onRenameTitle, onJumpToday } = mount({ view: pageView("journal") });
    const h1 = host.querySelector("h1") as HTMLElement;
    h1.click();

    expect(onJumpToday).toHaveBeenCalledTimes(1);
    expect(onRenameTitle).not.toHaveBeenCalled();
  });

  it("draws no rename glyph", () => {
    const { host } = mount({ view: pageView("journal") });
    expect(host.querySelector("[data-outl-rename-hint]")).toBeNull();
  });
});

/** Nothing has loaded yet, so there is no page to rename — and the boot
 *  placeholder must not advertise one. */
describe("JournalChrome: before the first page arrives", () => {
  it("neither renames nor hints", () => {
    const { host, onRenameTitle } = mount({ view: null });
    titleRegion(host).click();

    expect(onRenameTitle).not.toHaveBeenCalled();
    expect(host.querySelector("[data-outl-rename-hint]")).toBeNull();
  });
});
