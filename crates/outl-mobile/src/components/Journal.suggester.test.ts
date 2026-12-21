import { afterEach, describe, expect, it, vi } from "vitest";
import { createRoot, createSignal } from "solid-js";

import {
  createNativeSuggester,
  type SuggesterBranch,
} from "./Journal.suggester";
import {
  HIDE_MESSAGE,
  getNativeSuggesterState,
  setNativeSuggesterState,
} from "../lib/native-suggester";

const commands = vi.hoisted(() => ({
  openRef: vi.fn(),
  searchEmojis: vi.fn(),
  searchPages: vi.fn(),
  searchPersons: vi.fn(),
}));
vi.mock("@outl/shared/api/commands", () => commands);

/**
 * The chip strip's two halves, moved out of `Journal.tsx` unchanged:
 * the effect that publishes `window.__outlSuggesterState` as the user
 * types, and the callback UIKit / `<SuggesterStrip />` calls on a tap.
 *
 * What a refactor breaks here is the precedence (emoji over ref, a
 * leading branch over both), the dedup that keeps one query from
 * fetching per keystroke, and the token that drops a stale reply.
 */

interface Win {
  __outlSuggesterPicked?: (slug: string, kind: string) => void;
}

function page(slug: string, title = slug, kind = "page") {
  return { id: `id-${slug}`, slug, title, kind };
}

function textarea(value: string): HTMLTextAreaElement {
  const el = document.createElement("textarea");
  document.body.appendChild(el);
  el.value = value;
  el.setSelectionRange(value.length, value.length);
  return el;
}

function harness(initial: string, leading?: SuggesterBranch[]) {
  const el = textarea(initial);
  let dispose!: () => void;
  const state = createRoot((d) => {
    dispose = d;
    const [active, setActive] = createSignal<HTMLTextAreaElement | null>(el);
    const [draft, setDraft] = createSignal(initial);
    const [editingId, setEditingId] = createSignal<string | null>("b1");
    createNativeSuggester({
      activeTextarea: active,
      draft,
      editingId,
      setDraft,
      leading,
    });
    return { setActive, draft, setDraft, setEditingId };
  });
  /** Type `value` with the caret at its end, as the textarea would. */
  function type(value: string) {
    el.value = value;
    el.setSelectionRange(value.length, value.length);
    state.setDraft(value);
  }
  function pick(slug: string, kind: string) {
    const cb = (window as Win).__outlSuggesterPicked;
    if (!cb) throw new Error("no picked callback registered");
    cb(slug, kind);
  }
  return { el, state, type, pick, dispose };
}

afterEach(() => {
  vi.clearAllMocks();
  setNativeSuggesterState(null);
  document.body.innerHTML = "";
});

describe("createNativeSuggester — publishing", () => {
  it("publishes `load` at once and the `later` message when the slow source answers", async () => {
    const first = { action: "show", items: [{ slug: "a", title: "/a", kind: "command" }] } as const;
    const more = { action: "show", items: [{ slug: "b", title: "/b", kind: "command" }] } as const;
    let arrive!: (m: typeof more) => void;
    const branch: SuggesterBranch = {
      detect: (value) =>
        value.startsWith("/")
          ? {
              key: "slash:",
              load: async () => first as never,
              later: () => new Promise((r) => (arrive = r as never)),
            }
          : null,
    };
    const h = harness("/", [branch]);
    await vi.waitFor(() => expect(getNativeSuggesterState()).toMatchObject({ items: [{ title: "/a" }] }));
    arrive(more);
    await vi.waitFor(() => expect(getNativeSuggesterState()).toMatchObject({ items: [{ title: "/b" }] }));
    h.dispose();
  });

  it("publishes page chips for an open [[ref", async () => {
    commands.searchPages.mockResolvedValue([page("foo", "Foo")]);
    const h = harness("see [[fo");
    await vi.waitFor(() =>
      expect(getNativeSuggesterState()).toMatchObject({
        action: "show",
        items: [{ title: "Foo", kind: "page" }],
      }),
    );
    expect(commands.searchPages).toHaveBeenCalledWith("fo");
    h.dispose();
  });

  it("asks once per query, not once per draft change", async () => {
    commands.searchPages.mockResolvedValue([page("foo")]);
    const h = harness("[[fo");
    // A draft change that leaves the query where it was (the caret
    // has not moved) must not refetch.
    h.state.setDraft("[[fo ");
    h.state.setDraft("[[fo");
    await vi.waitFor(() => expect(getNativeSuggesterState()).not.toBeNull());
    expect(commands.searchPages).toHaveBeenCalledTimes(1);
    h.dispose();
  });

  it("prefers an open :shortcode over a ref at the same caret", async () => {
    commands.searchEmojis.mockResolvedValue([
      { shortcode: "tada", glyph: "🎉" },
    ]);
    const h = harness("[[x :ta");
    await vi.waitFor(() =>
      expect(getNativeSuggesterState()).toEqual({
        action: "show",
        items: [{ slug: "tada", title: "🎉", kind: "emoji" }],
      }),
    );
    expect(commands.searchEmojis).toHaveBeenCalledWith("ta", 8);
    expect(commands.searchPages).not.toHaveBeenCalled();
    h.dispose();
  });

  it("hides the strip when a query matches nothing", async () => {
    commands.searchPages.mockResolvedValue([]);
    const h = harness("[[zz");
    await vi.waitFor(() =>
      expect(getNativeSuggesterState()).toEqual(HIDE_MESSAGE),
    );
    h.dispose();
  });

  it("asks persons for a mention and offers to create one", async () => {
    commands.searchPersons.mockResolvedValue([]);
    const h = harness("ping @ana");
    await vi.waitFor(() =>
      expect(getNativeSuggesterState()).toMatchObject({ action: "show" }),
    );
    expect(commands.searchPersons).toHaveBeenCalledWith("ana");
    expect(commands.searchPages).not.toHaveBeenCalled();
    h.dispose();
  });

  it("drops a reply that a newer query overtook", async () => {
    let first!: (v: unknown[]) => void;
    commands.searchPages
      .mockReturnValueOnce(new Promise((r) => (first = r)))
      .mockResolvedValueOnce([page("bar")]);
    const h = harness("[[fo");
    h.type("[[ba");
    await vi.waitFor(() =>
      expect(getNativeSuggesterState()).toMatchObject({
        items: [{ slug: "bar" }],
      }),
    );
    first([page("foo")]);
    await Promise.resolve();
    expect(getNativeSuggesterState()).toMatchObject({
      items: [{ slug: "bar" }],
    });
    h.dispose();
  });

  it("clears the strip when the edit ends", async () => {
    commands.searchPages.mockResolvedValue([page("foo")]);
    const h = harness("[[fo");
    await vi.waitFor(() => expect(getNativeSuggesterState()).not.toBeNull());
    h.state.setEditingId(null);
    expect(getNativeSuggesterState()).toBeNull();
    h.dispose();
  });

  it("clears the strip when the caret leaves the ref", async () => {
    commands.searchPages.mockResolvedValue([page("foo")]);
    const h = harness("[[fo");
    await vi.waitFor(() => expect(getNativeSuggesterState()).not.toBeNull());
    h.type("[[foo]] done");
    expect(getNativeSuggesterState()).toBeNull();
    h.dispose();
  });
});

describe("createNativeSuggester — picking", () => {
  it("splices a picked page into the ref and parks the caret after it", () => {
    const h = harness("see [[fo and more");
    h.el.setSelectionRange(8, 8);
    h.pick("foo", "page");
    expect(h.el.value).toBe("see [[foo]] and more");
    expect(h.state.draft()).toBe("see [[foo]] and more");
    expect(h.el.selectionStart).toBe(11);
    expect(commands.openRef).not.toHaveBeenCalled();
    h.dispose();
  });

  it("materialises the person page for a picked mention", () => {
    commands.openRef.mockResolvedValue(undefined);
    const h = harness("ping @an");
    h.pick("Ana", "page");
    expect(commands.openRef).toHaveBeenCalledWith("@Ana");
    expect(h.el.value).toContain("Ana");
    h.dispose();
  });

  it("splices a picked emoji as its :shortcode: literal", () => {
    const h = harness("party :ta");
    h.pick("tada", "emoji");
    expect(h.el.value).toBe("party :tada:");
    expect(h.state.draft()).toBe("party :tada:");
    h.dispose();
  });

  it("does nothing on a pick with no textarea", () => {
    const h = harness("[[fo");
    h.state.setActive(null);
    h.pick("foo", "page");
    expect(h.el.value).toBe("[[fo");
    h.dispose();
  });

  it("unregisters the picked callback when the owner is disposed", () => {
    const h = harness("");
    expect((window as Win).__outlSuggesterPicked).toBeTypeOf("function");
    h.dispose();
    expect((window as Win).__outlSuggesterPicked).toBeUndefined();
  });
});

describe("createNativeSuggester — leading branches", () => {
  /** A stand-in for the `/` menu a later change adds: claims a `!q`
   *  trigger before emoji and ref, and owns the `"command"` chip. */
  function bang(): SuggesterBranch & { picked: string[] } {
    const picked: string[] = [];
    return {
      picked,
      detect: (value, cursor) => {
        const at = value.lastIndexOf("!", cursor);
        if (at < 0) return null;
        const q = value.slice(at + 1, cursor);
        return {
          key: `bang:${q}`,
          load: async () => ({
            action: "show",
            items: [{ slug: q, title: `!${q}`, kind: "page" }],
          }),
        };
      },
      pick: (_el, slug, kind) => {
        if (kind !== "command") return false;
        picked.push(slug);
        return true;
      },
    };
  }

  it("runs before emoji and ref detection", async () => {
    const branch = bang();
    const h = harness("[[x :ta !go", [branch]);
    await vi.waitFor(() =>
      expect(getNativeSuggesterState()).toMatchObject({
        items: [{ title: "!go" }],
      }),
    );
    expect(commands.searchEmojis).not.toHaveBeenCalled();
    expect(commands.searchPages).not.toHaveBeenCalled();
    h.dispose();
  });

  it("claims the chip kinds it owns and leaves the rest to ref", () => {
    const branch = bang();
    const h = harness("[[fo", [branch]);
    h.pick("go", "command");
    expect(branch.picked).toEqual(["go"]);
    expect(h.el.value).toBe("[[fo");

    h.pick("foo", "page");
    expect(branch.picked).toEqual(["go"]);
    expect(h.el.value).toBe("[[foo]]");
    h.dispose();
  });

  it("tells a branch when the edit session ends, so it holds nothing over", () => {
    const reset = vi.fn();
    const h = harness("!go", [{ ...bang(), reset }]);
    expect(reset).not.toHaveBeenCalled();
    h.state.setEditingId(null);
    expect(reset).toHaveBeenCalledTimes(1);
    h.dispose();
  });
});
