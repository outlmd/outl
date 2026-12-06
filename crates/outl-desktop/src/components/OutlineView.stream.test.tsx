/**
 * Which body `<OutlineView />` picks: the journal stream, or the single
 * live day. The stream is on by default; the preference only turns it off.
 */
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { BlockNode, PageMeta } from "@outl/shared/api/types";

vi.mock("./JournalStream", () => ({
  JournalStream: () => <div data-stub="stream" />,
}));
vi.mock("./LiveDayBody", () => ({
  LiveDayBody: (p: { inStream?: boolean }) => (
    <div data-stub="live" data-in-stream={p.inStream ? "true" : "false"} />
  ),
}));
vi.mock("./PageHeader", () => ({ PageHeader: () => null }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

import {
  readStreamPreference,
  setStreamEnabled,
  STREAM_PREF_KEY,
} from "../lib/journal-stream-store";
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

const body = () => document.querySelector("[data-stub]")?.getAttribute("data-stub");

beforeEach(() => {
  localStorage.clear();
  setStreamEnabled(true);
  setAppState("page", page("journal"));
  setOutline([block("b1")]);
  setAppState("focusBlockId", null);
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setAppState("focusBlockId", null);
});

describe("OutlineView body switch", () => {
  it("the_stream_is_on_by_default_and_the_preference_turns_it_off", () => {
    const empty = { getItem: () => null, setItem: () => {} };
    expect(readStreamPreference(empty)).toBe(true);
    expect(readStreamPreference({ getItem: () => "true", setItem: () => {} })).toBe(true);
    expect(readStreamPreference({ getItem: () => "false", setItem: () => {} })).toBe(false);

    mount();
    expect(body()).toBe("stream");
    setStreamEnabled(false);
    expect(localStorage.getItem(STREAM_PREF_KEY)).toBe("false");
    expect(body()).toBe("live");
    setStreamEnabled(true);
    expect(body()).toBe("stream");
  });

  it("stream_is_hidden_while_zoomed", () => {
    mount();
    expect(body()).toBe("stream");
    setAppState("focusBlockId", "b1");
    expect(appState.focusBlockId).toBe("b1");
    expect(body()).toBe("live");
    setAppState("focusBlockId", null);
    expect(body()).toBe("stream");
  });

  it("a_page_that_is_not_a_journal_never_streams", () => {
    setAppState("page", page("page"));
    mount();
    expect(body()).toBe("live");
    expect(document.querySelector("[data-stub=live]")?.getAttribute("data-in-stream")).toBe("false");
  });
});
