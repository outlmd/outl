/**
 * The sidebar mini calendar must move when the user steps or jumps the
 * month, including while a journal page is open (#665). The month snap
 * to the open journal is meant to fire only when the open journal day
 * changes, never in reaction to the month the user is looking at.
 *
 * The month is read through the day cells' `title` (`YYYY-MM-DD`), which
 * does not depend on the locale the label is formatted in.
 */
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { PageMeta } from "@outl/shared/api/types";

vi.mock("@outl/shared/api/commands", () => ({
  listPages: vi.fn(() => Promise.resolve([])),
  openJournalFor: vi.fn(),
  openPageBySlug: vi.fn(),
  deletePage: vi.fn(),
}));
vi.mock("../lib/page-menu", () => ({ openPageMenu: vi.fn() }));

import { appState, setAppState } from "../lib/store";
import { Sidebar } from "./Sidebar";

function journal(slug: string): PageMeta {
  return { id: `id-${slug}`, slug, title: slug, kind: "journal" } as PageMeta;
}

function regular(slug: string): PageMeta {
  return { id: `id-${slug}`, slug, title: slug, kind: "page" } as PageMeta;
}

let dispose: (() => void) | undefined;
let host: HTMLElement;

function mount() {
  host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(
    () => <Sidebar onToday={vi.fn()} onPickPage={vi.fn()} />,
    host,
  );
}

const cell = (slug: string) => host.querySelector(`button[title="${slug}"]`);
const click = (selector: string) =>
  (host.querySelector(selector) as HTMLButtonElement).click();
const next = () => click('[aria-label="Next month"]');
const previous = () => click('[aria-label="Previous month"]');

beforeEach(() => {
  setAppState("page", null);
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setAppState("page", null);
  vi.useRealTimers();
  vi.clearAllMocks();
});

describe("Sidebar calendar on a journal page", () => {
  it("next and previous month move the calendar", () => {
    setAppState("page", journal("2026-03-15"));
    mount();
    expect(cell("2026-03-01")).not.toBeNull();

    next();
    expect(cell("2026-04-01")).not.toBeNull();
    expect(cell("2026-03-01")).toBeNull();

    previous();
    previous();
    expect(cell("2026-02-01")).not.toBeNull();
    expect(cell("2026-03-01")).toBeNull();
  });

  it("the month label jumps to the current month", () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2026, 8, 20, 12));
    setAppState("page", journal("2020-01-10"));
    mount();
    expect(cell("2020-01-01")).not.toBeNull();

    click('[title="Jump to current month"]');
    expect(cell("2026-09-01")).not.toBeNull();
    expect(cell("2020-01-01")).toBeNull();
  });

  it("opening a journal in another month snaps the calendar to it", () => {
    setAppState("page", journal("2026-03-15"));
    mount();
    next();
    expect(cell("2026-04-01")).not.toBeNull();

    setAppState("page", journal("2026-07-02"));
    expect(cell("2026-07-01")).not.toBeNull();
    expect(cell("2026-04-01")).toBeNull();
  });

  it("arriving from a regular page snaps the calendar to the journal", () => {
    setAppState("page", regular("notes"));
    mount();
    next();
    next();
    expect(cell("2026-03-01")).toBeNull();

    setAppState("page", journal("2019-11-05"));
    expect(cell("2019-11-01")).not.toBeNull();
  });

  it("a commit on the same journal keeps the month the user stepped to", () => {
    setAppState("page", journal("2026-03-15"));
    mount();
    next();
    expect(cell("2026-04-01")).not.toBeNull();

    // A content commit hands the store a fresh `PageMeta` for the same page.
    setAppState("page", { ...appState.page! });
    expect(cell("2026-04-01")).not.toBeNull();
    expect(cell("2026-03-01")).toBeNull();
  });
});
