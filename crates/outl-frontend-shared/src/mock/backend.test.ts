import { describe, expect, it } from "vitest";
import type { Backlink, BacklinkFilter, PageBacklinks, PageView, SectionFolds } from "../api/types";
import { createMockBackend, MockWorkspace } from "./index";
import { wantsMock } from "./index";
import { tokenize } from "./tokenize";
import { REF_DEMO_ID } from "./workspace";

const today = new Date(2026, 9, 11);
const fresh = () => createMockBackend(new MockWorkspace(today), today);

describe("mock backend", () => {
  it("opens today's journal with fixture blocks", () => {
    const view = fresh()("open_today_journal") as PageView;
    expect(view.page.slug).toBe("2026-10-11");
    expect(view.page.kind).toBe("journal");
    expect(view.outline.length).toBeGreaterThan(0);
  });

  it("creates an empty journal for a day it has never seen", () => {
    const view = fresh()("open_journal_for", { slug: "2026-01-02" }) as PageView;
    expect(view.page.slug).toBe("2026-01-02");
  });

  it("edits a block and retokenizes it", () => {
    const call = fresh();
    const view = call("open_today_journal") as PageView;
    const id = view.outline[0].id;
    const next = call("edit_block", { pageId: view.page.id, id, text: "TODO ping [[outl]]" }) as PageView;
    expect(next.outline[0].todo).toBe("TODO");
    expect(next.outline[0].tokens).toContainEqual({ kind: "ref", value: "outl" });
  });

  it("finds backlinks from refs and tags across pages", () => {
    const reply = fresh()("page_backlinks", { slug: "outl" }) as { backlinks: unknown[] };
    expect(reply.backlinks.length).toBe(2);
  });

  it("the backlinks reply carries the filter and the unfiltered total", () => {
    const call = fresh();
    const reply = call("page_backlinks", { slug: "outl" }) as {
      backlinks: unknown[];
      backlinks_filter: { clauses: unknown[] };
      backlinks_total: number;
    };
    expect(reply.backlinks_filter).toEqual({ clauses: [] });
    expect(reply.backlinks_total).toBe(reply.backlinks.length);
    const filter = { clauses: [{ facet: { kind: "text", query: "x" }, exclude: false }] };
    const set = call("set_backlinks_filter", { slug: "outl", filter }) as typeof reply;
    expect(set.backlinks_filter).toEqual(filter);
    expect(call("backlink_facets", { slug: "outl" })).toEqual([]);
  });

  it("answers null for a command it does not know", () => {
    expect(fresh()("not_a_command")).toBeNull();
  });

  it("renames a page, and answers exists when the name is taken", () => {
    const call = fresh();
    const renamed = call("rename_page", { page: "design", newName: "Visual System" }) as {
      status: string;
      view: PageView;
    };
    expect(renamed.status).toBe("renamed");
    expect(renamed.view.page.slug).toBe("visual-system");
    expect(renamed.view.page.title).toBe("Visual System");

    const taken = call("rename_page", { page: "visual-system", newName: "outl" }) as {
      status: string;
      existing: { slug: string };
    };
    expect(taken).toMatchObject({ status: "exists", existing: { slug: "outl" } });
  });

  it("merges one page into another and drops the source", () => {
    const call = fresh();
    const reply = call("merge_pages", { source: "design", target: "outl" }) as {
      view: PageView;
      report: { moved_blocks: number; source_slug: string };
    };
    expect(reply.view.page.slug).toBe("outl");
    expect(reply.report).toMatchObject({ source_slug: "design", moved_blocks: 1 });
    expect(reply.view.outline.some((b) => b.text === "Notes on the visual system")).toBe(true);
    expect((call("list_all_pages") as { slug: string }[]).some((p) => p.slug === "design")).toBe(false);
  });

  it("refuses to rename or merge a journal", () => {
    const call = fresh();
    expect(() => call("rename_page", { page: "2026-10-11", newName: "x" })).toThrow(/journal/);
    expect(() => call("merge_pages", { source: "2026-10-11", target: "outl" })).toThrow(/journal/);
  });

  it("serves every preset palette", () => {
    const names = fresh()("list_themes") as string[];
    expect(names).toContain("outl");
    expect(names).toHaveLength(11);
  });
});

describe("mock resolve_embeds", () => {
  it("resolves seeded handles with their source page and block, and omits unknown ones", () => {
    const call = fresh();
    const out = call("resolve_embeds", { handles: ["blk-0utl01", "blk-zzzzzz"] }) as Record<
      string,
      { page_slug: string; block_id: string }
    >;
    expect(Object.keys(out)).toEqual(["blk-0utl01"]);
    expect(out["blk-0utl01"].page_slug).toBe("outl");
    expect(out["blk-0utl01"].block_id).toBeTruthy();
  });
});

describe("mock page view", () => {
  type Reply = { view: { html: string } | null; run: { applied: number } };
  const view = (call: ReturnType<typeof fresh>, slug: string) =>
    call("plugin_page_view", { slug }) as { kind: string; html: string; commands: string[]; plugin_id: string } | null;

  it("draws demo-card as a rich view with the bump command", () => {
    const v = view(fresh(), "demo-card");
    expect(v?.kind).toBe("rich");
    expect(v?.plugin_id).toBe("page-view-demo");
    expect(v?.commands).toEqual(["bump"]);
    expect(v?.html).toContain('<div class="count">3</div>');
    expect(v?.html).toContain("parent.postMessage");
  });

  it("opens demo-card with its type, so the client asks for the view", () => {
    const opened = fresh()("open_page_by_slug", { slug: "demo-card" }) as PageView;
    expect(opened.page.page_type).toBe("demo-card");
    expect(opened.page_properties).toContainEqual(["count", "3"]);
  });

  it("draws nothing for another page", () => {
    expect(view(fresh(), "outl")).toBeNull();
  });

  it("draws the reader's article with its two highlights", () => {
    const v = view(fresh(), "what-a-good-index-card-remembers");
    expect(v?.kind).toBe("rich");
    expect(v?.plugin_id).toBe("app.outl.examples.reader");
    expect(v?.html).toContain("<!doctype html>");
    expect(v?.html?.match(/<mark /g)).toHaveLength(2);
    expect(v?.commands).toContain("highlight");
  });

  it("draws the reader's queue with the three demo articles", () => {
    const v = view(fresh(), "reading-queue");
    expect(v?.kind).toBe("rich");
    for (const title of ["A Small Case for Slow Mail", "Notes on Keeping a Garden Ledger", "What a Good Index Card Remembers"]) {
      expect(v?.html).toContain(title);
    }
  });

  it("opens the reader pages with their type, the article with a highlight and its note", () => {
    const call = fresh();
    const article = call("open_page_by_slug", { slug: "what-a-good-index-card-remembers" }) as PageView;
    expect(article.page.page_type).toBe("article");
    expect(article.page_properties).toContainEqual(["reading", "done"]);
    expect(article.outline.map((b) => b.properties)).toEqual([[["at", "3"]], [["at", "7:12-58"]]]);
    expect(article.outline[1].children).toHaveLength(1);
    expect((call("open_page_by_slug", { slug: "reading-queue" }) as PageView).page.page_type).toBe("reading-queue");
  });

  it("a reader command answers with the same view, since the mock runs no plugin", () => {
    const call = fresh();
    const reply = call("plugin_page_command", {
      pluginId: "app.outl.examples.reader",
      slug: "reading-queue",
      command: "done",
      argsJson: "{}",
    }) as Reply;
    expect(reply.view).toEqual(view(call, "reading-queue"));
  });

  it("bump raises the count and returns the new view", () => {
    const call = fresh();
    const reply = call("plugin_page_command", {
      pluginId: "page-view-demo",
      slug: "demo-card",
      command: "bump",
      argsJson: "{}",
    }) as Reply;
    expect(reply.view?.html).toContain('<div class="count">4</div>');
    expect(view(call, "demo-card")?.html).toContain('<div class="count">4</div>');
  });
});

describe("wantsMock", () => {
  it("reads the query string", () => {
    expect(wantsMock("?mock=1")).toBe(true);
    expect(wantsMock("?mock")).toBe(true);
    expect(wantsMock("?mock=0")).toBe(false);
    expect(wantsMock("")).toBe(false);
  });

  describe("synced view state", () => {
    const clause = (slug: string): BacklinkFilter => ({
      clauses: [{ facet: { kind: "page", slug, label: slug, page_id: null }, exclude: false }],
    });

    it("open_replies_carry_the_defaults_and_set_section_folded_stores_a_fold", () => {
      const call = fresh();
      const view = call("open_today_journal") as PageView;
      expect(view.section_folds).toEqual({ backlinks: false, nested_pages: false, namespace_mentions: true });
      const next = call("set_section_folded", { section: "nested-pages", folded: true }) as SectionFolds;
      expect(next.nested_pages).toBe(true);
      expect((call("open_today_journal") as PageView).section_folds?.nested_pages).toBe(true);
    });

    it("a_saved_filter_comes_back_on_the_reply_and_on_the_next_open", () => {
      const call = fresh();
      const base: BacklinkFilter = { clauses: [] };
      const reply = call("set_backlinks_filter", { slug: "outl", base, filter: clause("a") }) as PageBacklinks;
      expect(reply.saved_backlinks_filter).toEqual(clause("a"));
      expect((call("page_backlinks", { slug: "outl" }) as PageBacklinks).saved_backlinks_filter).toEqual(clause("a"));
      expect((call("open_page_by_slug", { slug: "outl" }) as PageView).saved_backlinks_filter).toEqual(clause("a"));
    });

    it("the_order_is_workspace_state_and_open_views_carry_it", () => {
      const call = fresh();
      const reply = call("set_backlinks_order", { order: "oldest", slug: "outl" }) as PageBacklinks;
      expect(reply.backlinks_order).toBe("oldest");
      expect((call("open_today_journal") as PageView).backlinks_order).toBe("oldest");
    });
  });
});

describe("mock incoming block references", () => {
  const target = REF_DEMO_ID;

  it("counts distinct citing blocks, refs and embeds alike, and omits zero", () => {
    const call = fresh();
    expect(call("block_ref_counts", { ids: [target, "mock-nothing"] })).toEqual({ [target]: 3 });
    expect(call("block_ref_counts", { ids: [] })).toEqual({});
  });

  it("lists each citing block with its page and breadcrumb", () => {
    const rows = fresh()("block_ref_backlinks", { id: target }) as Backlink[];
    expect(rows).toHaveLength(3);
    expect(new Set(rows.map((r) => r.source_page?.slug))).toEqual(new Set(["2026-10-10", "outl"]));
    expect(rows.every((r) => r.source_block.tokens.some((t) => t.kind === "blockref" || t.kind === "embed"))).toBe(true);
  });

  it("tokenizes ref and embed handles", () => {
    expect(tokenize(`a ((blk-x)) b !((blk-y))`).map((t) => t.kind)).toEqual(["plain", "blockref", "plain", "embed"]);
  });
});
