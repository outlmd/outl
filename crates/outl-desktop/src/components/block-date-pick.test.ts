/**
 * The `/date` picker's state machine, driven against a real textarea.
 *
 * What it must never do is the subject of most cases here: format a
 * date (the text comes from `resolveInsertCommand`), read the machine
 * clock (today is the backend's `todaySlug`), or swallow a key it does
 * not own (a typed letter closes the picker and still types).
 */
import { createRoot } from "solid-js";
import { type Mock, afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { resolveInsertCommand } from "@outl/shared/api/commands";
import { detectSlashContext } from "@outl/shared/autocomplete";

import { type BlockDatePick, createBlockDatePick } from "./block-date-pick";

vi.mock("@outl/shared/api/commands", () => ({
  resolveInsertCommand: vi.fn(async (_name: string, args?: string) => `[[${args}]]`),
}));

const TODAY = "2026-11-18";

let ta: HTMLTextAreaElement;
let today: string | null;
let onError: Mock<(message: string) => void>;
let setText: Mock<(value: string) => void>;
let dispose: () => void;
let pick: BlockDatePick;

beforeEach(() => {
  ta = document.createElement("textarea");
  document.body.appendChild(ta);
  today = TODAY;
  onError = vi.fn();
  setText = vi.fn();
  createRoot((d) => {
    dispose = d;
    pick = createBlockDatePick({
      textarea: () => ta,
      setText,
      todaySlug: () => today,
      onError,
    });
  });
});

afterEach(() => {
  dispose();
  vi.clearAllMocks();
  document.body.innerHTML = "";
});

/** Put `value` in the textarea with the caret at `caret`, then accept
 *  the `/date` row the way `block-suggest` does. */
function beginAt(value: string, caret: number) {
  ta.value = value;
  ta.setSelectionRange(caret, caret);
  const ctx = detectSlashContext(value, caret);
  if (!ctx) throw new Error(`no slash trigger at ${caret} in ${value}`);
  pick.begin(ctx, "date");
}

function key(k: string, init: KeyboardEventInit = {}): KeyboardEvent {
  return new KeyboardEvent("keydown", { key: k, cancelable: true, ...init });
}

async function settle() {
  for (let i = 0; i < 5; i += 1) await Promise.resolve();
}

describe("opening the picker", () => {
  it("removes the token and opens on the backend's today", () => {
    beginAt("nota /date fim", 10);

    expect(ta.value).toBe("nota  fim");
    expect(ta.selectionStart).toBe(5);
    expect(setText).toHaveBeenCalledWith("nota  fim");
    expect(pick.open()).toBe(true);
    expect(pick.cursor()).toBe(TODAY);
  });

  it("refuses to open before today is known, and says so", () => {
    today = null;
    beginAt("/date", 5);

    expect(pick.open()).toBe(false);
    expect(onError).toHaveBeenCalled();
    expect(ta.value).toBe("");
  });
});

describe("the keys the picker owns", () => {
  it.each([
    ["ArrowRight", "2026-11-19"],
    ["ArrowLeft", "2026-11-17"],
    ["ArrowDown", "2026-11-25"],
    ["ArrowUp", "2026-11-11"],
    ["PageDown", "2026-12-18"],
    ["PageUp", "2026-10-18"],
  ])("%s moves the cursor to %s and is consumed", (k, want) => {
    beginAt("/date", 5);
    const e = key(k);

    expect(pick.handleKey(e)).toBe(true);
    expect(e.defaultPrevented).toBe(true);
    expect(pick.cursor()).toBe(want);
  });

  it("`t` jumps back to today", () => {
    beginAt("/date", 5);
    pick.handleKey(key("PageDown"));
    pick.handleKey(key("ArrowRight"));

    expect(pick.handleKey(key("t"))).toBe(true);
    expect(pick.cursor()).toBe(TODAY);
  });

  it("Enter inserts the catalog's text at the caret, mid-text", async () => {
    beginAt("nota /date fim", 10);
    pick.handleKey(key("ArrowRight"));

    expect(pick.handleKey(key("Enter"))).toBe(true);
    await settle();

    expect(resolveInsertCommand).toHaveBeenCalledWith("date", "2026-11-19");
    expect(ta.value).toBe("nota [[2026-11-19]] fim");
    expect(ta.selectionStart).toBe("nota [[2026-11-19]]".length);
    expect(setText).toHaveBeenLastCalledWith("nota [[2026-11-19]] fim");
    expect(pick.open()).toBe(false);
  });

  it("Esc closes and leaves the block without the token", () => {
    beginAt("nota /date fim", 10);
    const e = key("Escape");

    expect(pick.handleKey(e)).toBe(true);
    expect(e.defaultPrevented).toBe(true);
    expect(pick.open()).toBe(false);
    expect(ta.value).toBe("nota  fim");
    expect(resolveInsertCommand).not.toHaveBeenCalled();
  });
});

describe("keys the picker does not own", () => {
  it("a typed letter closes the picker and is passed on", () => {
    beginAt("/date", 5);
    const e = key("x");

    expect(pick.handleKey(e)).toBe(false);
    expect(e.defaultPrevented).toBe(false);
    expect(pick.open()).toBe(false);
  });

  it("a modified arrow is a different chord: closes and passes on", () => {
    beginAt("/date", 5);
    const e = key("ArrowRight", { metaKey: true });

    expect(pick.handleKey(e)).toBe(false);
    expect(pick.cursor()).toBe(TODAY);
    expect(pick.open()).toBe(false);
  });

  it("a bare modifier press keeps the picker open", () => {
    beginAt("/date", 5);

    expect(pick.handleKey(key("Shift", { shiftKey: true }))).toBe(false);
    expect(pick.open()).toBe(true);
  });

  it("does nothing while closed", () => {
    expect(pick.handleKey(key("ArrowRight"))).toBe(false);
  });
});

describe("where a pick lands", () => {
  it("follows a caret the user moved while the picker was open", async () => {
    beginAt("nota /date fim", 10);
    // A click in the text: focus never left the textarea, so the
    // caret moves and the picker stays open.
    ta.setSelectionRange(9, 9);

    pick.handleKey(key("Enter"));
    await settle();

    expect(ta.value).toBe("nota  fim[[2026-11-18]]");
    expect(ta.selectionStart).toBe(ta.value.length);
  });

  it("keeps text typed during the round-trip after the link, caret after it", async () => {
    let answer: (text: string) => void = () => {};
    vi.mocked(resolveInsertCommand).mockImplementationOnce(
      () => new Promise<string>((resolve) => (answer = resolve)),
    );
    beginAt("nota /date fim", 10);
    pick.handleKey(key("Enter"));

    // The user keeps typing before the catalog answers.
    ta.value = "nota ab fim";
    ta.setSelectionRange(7, 7);
    answer("[[2026-11-18]]");
    await settle();

    expect(ta.value).toBe("nota [[2026-11-18]]ab fim");
    expect(ta.selectionStart).toBe("nota [[2026-11-18]]ab".length);
    expect(setText).toHaveBeenLastCalledWith("nota [[2026-11-18]]ab fim");
  });
});

describe("a pick that cannot land", () => {
  it("surfaces the catalog's refusal and leaves the text alone", async () => {
    vi.mocked(resolveInsertCommand).mockRejectedValueOnce("bad date");
    beginAt("nota /date fim", 10);

    await pick.pick("2026-11-20");

    expect(onError).toHaveBeenCalledWith("bad date");
    expect(ta.value).toBe("nota  fim");
  });

  it("writes nothing into an editor that unmounted while resolving", async () => {
    beginAt("/date", 5);
    ta.remove();
    setText.mockClear();

    await pick.pick("2026-11-20");

    expect(setText).not.toHaveBeenCalled();
  });
});
