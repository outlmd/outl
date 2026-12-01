/**
 * The calendar's "today" is the backend's `today_slug`, never the
 * webview's clock: `[calendar] timezone` can put the phone's own
 * `new Date()` on another day than the journal it opens, and the `/date`
 * sheet inserting a link has to agree with the day the header calls
 * today.
 */
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async () => ({ week_start: "monday" })),
}));

import { Calendar } from "./Calendar";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = "";
});

function mount(props: { todaySlug: string | null; title?: string }) {
  const onPick = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => (
      <Calendar
        open
        selectedSlug={null}
        todaySlug={props.todaySlug}
        title={props.title}
        onClose={() => {}}
        onPick={onPick}
      />
    ),
    host,
  );
  return { onPick };
}

function monthLabel(): string {
  const prev = document.querySelector('[aria-label="Previous month"]');
  return prev?.nextElementSibling?.textContent?.trim() ?? "";
}

function click(label: string) {
  document.querySelector<HTMLElement>(`[aria-label="${label}"]`)!.click();
}

describe("Calendar", () => {
  it("opens on the month of todaySlug, not the device clock", () => {
    mount({ todaySlug: "2031-03-15" });
    expect(monthLabel()).toBe("March 2031");
  });

  it("snaps back to todaySlug's month from the month label", () => {
    mount({ todaySlug: "2031-03-15" });
    click("Next month");
    click("Next month");
    expect(monthLabel()).toBe("May 2031");
    (document.querySelector('[aria-label="Previous month"]')!
      .nextElementSibling as HTMLElement).click();
    expect(monthLabel()).toBe("March 2031");
  });

  it("emits the tapped day's slug", () => {
    const { onPick } = mount({ todaySlug: "2031-03-15" });
    const day = [...document.querySelectorAll<HTMLButtonElement>("button")].find(
      (b) => b.textContent?.trim() === "20",
    );
    day!.click();
    expect(onPick).toHaveBeenCalledWith("2031-03-20");
  });

  it("lays out the month through the shared grid (Monday-first here)", async () => {
    mount({ todaySlug: "2026-11-18" });
    // November 2026 starts on a Sunday: six blanks before the 1st once
    // the week starts on Monday. Same rows `monthGrid` gives every client.
    await vi.waitFor(() => {
      const grid = document.querySelectorAll(".aspect-square");
      const first = [...grid].findIndex((c) => c.textContent?.trim() === "1");
      expect(first).toBe(6);
    });
  });

  it("moves to today's month once today resolves while the sheet is open", () => {
    const [today, setToday] = createSignal<string | null>(null);
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(
      () => (
        <Calendar open selectedSlug={null} todaySlug={today()} onClose={() => {}} onPick={() => {}} />
      ),
      host,
    );
    expect(monthLabel()).toBe("January 1970");
    setToday("2031-03-15");
    expect(monthLabel()).toBe("March 2031");
  });

  it("leaves a month the user moved to when today resolves late", () => {
    const [today, setToday] = createSignal<string | null>(null);
    const host = document.createElement("div");
    document.body.appendChild(host);
    dispose = render(
      () => (
        <Calendar open selectedSlug={null} todaySlug={today()} onClose={() => {}} onPick={() => {}} />
      ),
      host,
    );
    click("Next month");
    setToday("2031-03-15");
    expect(monthLabel()).toBe("February 1970");
  });

  it("names what the sheet is for when given a title", () => {
    mount({ todaySlug: "2031-03-15", title: "Insert a date" });
    expect(document.body.textContent).toContain("Insert a date");
  });
});
