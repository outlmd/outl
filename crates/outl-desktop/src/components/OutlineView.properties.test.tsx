/**
 * Where the page property band lives: inside the scroller on a single
 * page, so it scrolls with the body, and inside each day's header in the
 * journal stream.
 */
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, PageMeta } from "@outl/shared/api/types";

vi.mock("./JournalStream", () => ({
  JournalStream: (p: {
    header: (o: { page?: PageMeta; readOnly: boolean; placement: "first" }) => unknown;
  }) => <div data-stub="stream">{p.header({ readOnly: false, placement: "first" }) as never}</div>,
}));
vi.mock("./LiveDayBody", () => ({
  LiveDayBody: () => <div data-stub="live" />,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../lib/api", async (original) => ({
  ...(await original<object>()),
  knownPropertyKeys: () => Promise.resolve([]),
}));

import { setStreamEnabled } from "@outl/shared/journal-stream";
import { appState, setAppState, setOutline } from "../lib/store";
import { OutlineView } from "./OutlineView";

function block(id: string): BlockNode {
  return { id, text: id, todo: null, tokens: [], collapsed: false, properties: [], children: [] } as BlockNode;
}

const page = (kind: "journal" | "page"): PageMeta =>
  ({ id: `id-${kind}`, slug: kind === "journal" ? "2026-12-06" : "notes", title: "t", kind }) as PageMeta;

let dispose: (() => void) | undefined;

function mount() {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => <OutlineView />, host);
}

const q = <T extends Element = HTMLElement>(selector: string) => document.querySelector<T & HTMLElement>(selector);
const bands = () => document.querySelectorAll("[data-page-property-band]");

beforeEach(() => {
  localStorage.clear();
  setStreamEnabled(true);
  setAppState({ page: page("page"), pageProperties: [["icon", "x"]] as never, focusBlockId: null });
  setOutline([block("b1")]);
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setAppState({ page: null, pageProperties: [], focusBlockId: null, mode: "normal", visualAnchorId: null });
});

function expectBandInScroller() {
  expect(bands()).toHaveLength(1);
  const band = q("[data-outl-scroller] .outl-reading [data-page-property-band]")!;
  expect(band).not.toBeNull();
  const body = q("[data-stub=live]")!;
  expect(band.compareDocumentPosition(body) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(q("header [data-page-property-band]")).toBeNull();
  expect(q("header h1")).not.toBeNull();
  expect(q("[data-outl-scroller] h1")).toBeNull();
}

describe("OutlineView page properties", () => {
  it("a_single_page_scrolls_the_band_with_its_body", () => {
    mount();
    expectBandInScroller();
  });

  it("a_journal_with_the_stream_off_does_too", () => {
    setAppState("page", page("journal"));
    setStreamEnabled(false);
    mount();
    expectBandInScroller();
  });

  it("the_stream_keeps_one_band_in_the_day_header", () => {
    setAppState("page", page("journal"));
    mount();
    expect(bands()).toHaveLength(1);
    expect(q("[data-stub=stream] header [data-page-property-band]")).not.toBeNull();
    expect(document.querySelectorAll("header")).toHaveLength(1);
  });

  it("zoom_hides_the_band", () => {
    mount();
    setAppState("focusBlockId", "b1");
    expect(bands()).toHaveLength(0);
    setAppState("focusBlockId", null);
    expect(bands()).toHaveLength(1);
  });

  it("arrows_rove_from_the_title_into_the_band_and_wrap", () => {
    mount();
    const onWindow = vi.fn();
    window.addEventListener("keydown", onWindow);
    const arrow = (from: Element) =>
      from.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
    const stops = Array.from(document.querySelectorAll<HTMLElement>("[data-outl-header-stop]"));
    const toggle = q("[data-page-property-summary]")!;
    expect(stops).toContain(toggle);

    stops[0].focus();
    for (let i = 1; i <= stops.length; i++) {
      arrow(document.activeElement!);
      expect(document.activeElement).toBe(stops[i % stops.length]);
    }
    expect(onWindow).not.toHaveBeenCalled();

    arrow(q("[data-stub=live]")!);
    expect(onWindow).toHaveBeenCalledTimes(1);
    window.removeEventListener("keydown", onWindow);
  });

  it("the_pointer_on_the_band_does_not_select_blocks", () => {
    mount();
    const toggle = q("[data-page-property-summary]")!;
    const pointer = (type: string, y: number) =>
      toggle.dispatchEvent(new MouseEvent(type, { bubbles: true, button: 0, clientY: y }));
    pointer("pointerdown", 0);
    pointer("pointermove", 80);
    pointer("pointerup", 80);
    expect(appState.mode).toBe("normal");
    expect(appState.visualAnchorId).toBeNull();
    toggle.click();
    expect(q('[aria-label="Hide page properties"]')).not.toBeNull();
  });
});
