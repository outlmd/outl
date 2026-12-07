/**
 * What the cursor does when the Backlinks section folds.
 *
 * The fold itself is `@outl/shared/section-fold`'s; what is pinned here
 * is the landing and the draft, the two things the cursor-region gate
 * cannot give on its own.
 */
import { createRoot } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  foldReadTicket,
  hydrateSectionFolds,
  resetSectionFolds,
  setSectionFolded,
  sectionFolded,
} from "@outl/shared/section-fold";
import { editBacklinkBlock, pageBacklinks } from "@outl/shared/api/commands";
import type { Backlink, BlockNode, PageView } from "@outl/shared/api/types";

vi.mock("@outl/shared/api/commands", () => ({
  persistSectionFold: vi.fn(() => new Promise(() => {})),
  editBacklinkBlock: vi.fn(),
  editBlock: vi.fn(),
  listInsertCommands: vi.fn().mockResolvedValue([]),
  listTemplates: vi.fn().mockResolvedValue([]),
  openRef: vi.fn(),
  pageBacklinks: vi.fn(),
  pluginList: vi.fn().mockResolvedValue([]),
  resolveEmbeds: vi.fn().mockResolvedValue([]),
  resolvePageEmbeds: vi.fn().mockResolvedValue([]),
  searchBlocks: vi.fn().mockResolvedValue([]),
  searchEmojis: vi.fn().mockResolvedValue([]),
  searchPages: vi.fn().mockResolvedValue([]),
  searchPersons: vi.fn().mockResolvedValue([]),
  setBacklinksOrder: vi.fn(),
  toggleTodo: vi.fn(),
}));
vi.mock("@outl/shared/plugins/transformer-registry", () => ({
  runTransform: vi.fn(),
  transformerFor: vi.fn(() => null),
}));
vi.mock("@tauri-apps/plugin-clipboard-manager", () => ({ readText: vi.fn() }));

import { backlinkCursor } from "./cursor-region";
import {
  acceptPeerView,
  applyPeerFolds,
  installBacklinksFoldLanding,
  toggleBacklinksFold,
} from "./backlinks-fold";
import { buildHandlers } from "./action-handlers";
import { isEditing } from "./mode";
import { appState, setAppState, setOutline } from "./store";
import { InlineBacklinks } from "../components/InlineBacklinks";

const SOURCE = { id: "src-page", slug: "journal", title: "Journal", kind: "page" as const };

function block(id: string, text: string): BlockNode {
  return {
    id,
    text,
    todo: null,
    tokens: [{ kind: "plain", value: text }],
    collapsed: false,
    properties: [],
    children: [],
  };
}

function link(id: string, text: string): Backlink {
  return {
    block_id: id,
    todo: null,
    ancestors: [],
    source_page: SOURCE,
    source_block: block(id, text),
    source_block_path: [],
  };
}

let dispose: (() => void) | undefined;
let disposeLanding: (() => void) | undefined;

function mount(): HTMLElement {
  setAppState({
    page: { id: "open", slug: "project", title: "project", kind: "page" } as never,
    backlinksLoading: false,
    backlinks: [link("r1", "first cite"), link("r2", "second cite")],
    backlinksOrder: "newest",
    selectedBlockId: null,
    selectedBacklinkBlockId: null,
    editingBlockId: null,
    editingBacklink: null,
    lastError: null,
  });
  setOutline([block("o1", "one"), block("o2", "two")]);
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <InlineBacklinks />, host);
  return host;
}

beforeEach(() => {
  resetSectionFolds();
  disposeLanding = createRoot((d) => {
    installBacklinksFoldLanding();
    return d;
  });
});

afterEach(() => {
  disposeLanding?.();
  dispose?.();
  dispose = undefined;
  vi.clearAllMocks();
  resetSectionFolds();
  setAppState({
    page: null,
    backlinks: [],
    editingBacklink: null,
    selectedBlockId: null,
    selectedBacklinkBlockId: null,
  });
  setOutline([]);
  document.body.innerHTML = "";
});

describe("folding the Backlinks section", () => {
  it("folding_with_the_cursor_on_a_row_lands_on_the_last_outline_block", () => {
    mount();
    setAppState({ selectedBacklinkBlockId: "r2" });
    expect(backlinkCursor()).toBe("r2");

    toggleBacklinksFold();

    expect(sectionFolded("backlinks")).toBe(true);
    expect(appState.selectedBacklinkBlockId).toBeNull();
    expect(appState.selectedBlockId).toBe("o2");
  });

  it("folding_with_the_cursor_in_the_outline_leaves_it", () => {
    mount();
    setAppState({ selectedBlockId: "o1" });

    toggleBacklinksFold();

    expect(sectionFolded("backlinks")).toBe(true);
    expect(appState.selectedBlockId).toBe("o1");
  });

  it("unfolding_never_moves_the_cursor", () => {
    mount();
    setSectionFolded("backlinks", true);
    setAppState({ selectedBlockId: "o1" });

    toggleBacklinksFold();

    expect(sectionFolded("backlinks")).toBe(false);
    expect(appState.selectedBlockId).toBe("o1");
    expect(appState.selectedBacklinkBlockId).toBeNull();
  });

  it("the_chord_and_the_header_click_run_the_same_toggle", () => {
    const host = mount();
    const header = host.querySelector<HTMLElement>('[data-section-fold="backlinks"]');
    expect(header).not.toBeNull();
    setAppState({ selectedBacklinkBlockId: "r1" });

    header!.click();
    expect(sectionFolded("backlinks")).toBe(true);
    // The click landed the cursor exactly as the chord does.
    expect(appState.selectedBlockId).toBe("o2");

    // The chord's handler is `toggleBacklinksFold`.
    buildHandlers({
      setError: vi.fn(),
      setStatus: vi.fn(),
    } as unknown as Parameters<typeof buildHandlers>[0]).ToggleBacklinks?.();
    expect(sectionFolded("backlinks")).toBe(false);
  });

  it("folding_mid_edit_commits_the_draft", async () => {
    vi.mocked(editBacklinkBlock).mockResolvedValue({
      page: SOURCE,
      outline: [block("r1", "first cite, edited")],
      backlinks: [],
      backlinks_order: "newest",
    } as unknown as PageView);
    vi.mocked(pageBacklinks).mockResolvedValue(undefined as never);
    const host = mount();

    host.querySelector<HTMLElement>("[data-backlink-body] .cursor-text")!.click();
    const ta = host.querySelector("textarea")!;
    ta.focus();
    ta.value = "first cite, edited";
    ta.dispatchEvent(new Event("input", { bubbles: true }));

    toggleBacklinksFold();

    await vi.waitFor(() => {
      expect(editBacklinkBlock).toHaveBeenCalledWith("src-page", "r1", "first cite, edited");
    });
  });

  it("fold_then_unfold_while_editing_keeps_cursor_and_editor_in_agreement", () => {
    const host = mount();
    host.querySelector<HTMLElement>("[data-backlink-body] .cursor-text")!.click();
    expect(appState.editingBacklink).not.toBeNull();

    toggleBacklinksFold();
    toggleBacklinksFold();

    expect(isEditing()).toBe(false);
    expect(backlinkCursor()).toBeNull();
    expect(appState.selectedBlockId).toBe("o2");
  });
});

describe("a fold a peer made (RFC 0683)", () => {
  const PEER_FOLDED = { backlinks: true, nested_pages: false, namespace_mentions: true };

  it("a_peer_fold_hydrates_on_refresh", () => {
    mount();
    expect(sectionFolded("backlinks")).toBe(false);

    applyPeerFolds(PEER_FOLDED, foldReadTicket());

    expect(sectionFolded("backlinks")).toBe(true);
  });

  it("a_peer_fold_lands_the_backlink_cursor_on_the_outline", () => {
    mount();
    setAppState({ selectedBacklinkBlockId: "r2" });

    applyPeerFolds(PEER_FOLDED, foldReadTicket());

    expect(appState.selectedBacklinkBlockId).toBeNull();
    expect(appState.editingBacklink).toBeNull();
    expect(appState.selectedBlockId).toBe("o2");
  });

  it("a_peer_fold_with_the_cursor_in_the_outline_leaves_it", () => {
    mount();
    setAppState({ selectedBlockId: "o1" });

    applyPeerFolds(PEER_FOLDED, foldReadTicket());

    expect(sectionFolded("backlinks")).toBe(true);
    expect(appState.selectedBlockId).toBe("o1");
  });

  it("a_peer_unfold_never_moves_the_cursor", () => {
    mount();
    setSectionFolded("backlinks", true);
    // The write is still pending: it voids a ticket taken now.
    resetSectionFolds();
    applyPeerFolds(PEER_FOLDED, foldReadTicket());
    setAppState({ selectedBlockId: "o1" });

    applyPeerFolds({ ...PEER_FOLDED, backlinks: false }, foldReadTicket());

    expect(sectionFolded("backlinks")).toBe(false);
    expect(appState.selectedBlockId).toBe("o1");
  });

  it("a_reply_older_than_the_users_own_click_changes_nothing", () => {
    mount();
    const ticket = foldReadTicket();
    setSectionFolded("backlinks", true);
    setAppState({ selectedBacklinkBlockId: "r1" });

    applyPeerFolds({ ...PEER_FOLDED, backlinks: false }, ticket);

    expect(sectionFolded("backlinks")).toBe(true);
    // Still in the section: nothing was landed by a void hydration.
    expect(appState.selectedBacklinkBlockId).toBe("r1");
  });
});

describe("a fold that lands from any hydration", () => {
  const ALL_FOLDED = { backlinks: true, nested_pages: false, namespace_mentions: true };

  it("a_reply_to_another_sections_write_that_folds_backlinks_lands_the_cursor", () => {
    mount();
    setAppState({ selectedBacklinkBlockId: "r2" });

    // What a Mentions click's reply does: installs all three folds.
    hydrateSectionFolds(ALL_FOLDED, foldReadTicket());

    expect(sectionFolded("backlinks")).toBe(true);
    expect(appState.selectedBacklinkBlockId).toBeNull();
    expect(appState.selectedBlockId).toBe("o2");
  });

  it("a_peer_fold_over_an_open_row_editor_commits_the_draft", async () => {
    vi.mocked(editBacklinkBlock).mockResolvedValue({
      page: SOURCE,
      outline: [block("r1", "first cite, edited")],
      backlinks: [],
      backlinks_order: "newest",
    } as unknown as PageView);
    vi.mocked(pageBacklinks).mockResolvedValue(undefined as never);
    const host = mount();
    const ticket = foldReadTicket();

    host.querySelector<HTMLElement>("[data-backlink-body] .cursor-text")!.click();
    const ta = host.querySelector("textarea")!;
    ta.focus();
    ta.value = "first cite, edited";
    ta.dispatchEvent(new Event("input", { bubbles: true }));

    applyPeerFolds(ALL_FOLDED, ticket);

    await vi.waitFor(() => {
      expect(editBacklinkBlock).toHaveBeenCalledWith("src-page", "r1", "first cite, edited");
    });
  });
});

describe("a peer reply for a page that is no longer open", () => {
  it("still_installs_the_workspace_folds_but_reports_the_page_as_gone", () => {
    mount();
    const asked = { id: "gone-day", slug: "gone-day", title: "gone-day", kind: "journal" } as never;

    const same = acceptPeerView(
      asked,
      { backlinks: true, nested_pages: false, namespace_mentions: true },
      foldReadTicket(),
    );

    expect(same).toBe(false);
    expect(sectionFolded("backlinks")).toBe(true);
  });
});
