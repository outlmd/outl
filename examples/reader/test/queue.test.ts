import { describe, expect, test } from "bun:test";
import type { PageViewPage } from "@outl/plugin-sdk";
import {
  COUNTED_DONE,
  groupQueue,
  queueItems,
  queueView,
  readTab,
  textQueue,
  toItem,
  type QueueItem,
} from "../src/queue";
import { metaOf } from "../src/queue-view";
import { article, block, fakeCtx, page } from "./fake-ctx";

const item = (slug: string, over: Partial<QueueItem> = {}): QueueItem => ({
  slug,
  title: slug,
  site: "",
  state: "unread",
  progress: 0,
  saved: "2026-06-01",
  words: 0,
  ...over,
});

const queuePage = (form?: "rich" | "text"): PageViewPage => ({
  slug: "reading-queue",
  title: "reading-queue",
  kind: "page",
  props: { type: "reading-queue" },
  blocks: [],
  ...(form ? { form } : {}),
});

describe("groupQueue", () => {
  test("splits by state, reading by progress, the rest newest first then by title", () => {
    const g = groupQueue([
      item("r-low", { state: "reading", progress: 10 }),
      item("r-high", { state: "reading", progress: 80 }),
      item("r-mid", { state: "reading", progress: 50 }),
      item("old", { saved: "2026-05-01", title: "Zed" }),
      item("new-b", { saved: "2026-06-03", title: "Bee" }),
      item("new-a", { saved: "2026-06-03", title: "Ace" }),
      item("d1", { state: "done", saved: "2026-04-01" }),
      item("d2", { state: "done", saved: "2026-04-02" }),
    ]);
    expect(g.reading.map((i) => i.slug)).toEqual(["r-high", "r-mid", "r-low"]);
    expect(g.unread.map((i) => i.slug)).toEqual(["new-a", "new-b", "old"]);
    expect(g.done.map((i) => i.slug)).toEqual(["d2", "d1"]);
  });

  test("the order does not depend on the input order", () => {
    const items = [
      item("b", { title: "T" }),
      item("a", { title: "T" }),
      item("c", { title: "T" }),
    ];
    const forward = groupQueue(items).unread.map((i) => i.slug);
    expect(groupQueue([...items].reverse()).unread.map((i) => i.slug)).toEqual(
      forward,
    );
  });

  test("ties on progress fall back to the capture day", () => {
    const g = groupQueue([
      item("old", { state: "reading", progress: 30, saved: "2026-01-01" }),
      item("new", { state: "reading", progress: 30, saved: "2026-02-01" }),
    ]);
    expect(g.reading.map((i) => i.slug)).toEqual(["new", "old"]);
  });
});

describe("items", () => {
  test("toItem reads the data model", () => {
    const p = article("a", {
      title: "Real Title",
      site: "Example",
      progress: "40",
      reading: "reading",
      saved: "2026-06-01",
      words: "2300",
    });
    expect(toItem(p)).toEqual({
      slug: "a",
      title: "Real Title",
      site: "Example",
      state: "reading",
      progress: 40,
      saved: "2026-06-01",
      words: 2300,
    });
    expect(toItem(article("b")).words).toBe(0);
  });

  test("only articles are listed, and only done items are counted", () => {
    const f = fakeCtx({
      pages: [
        article("u"),
        article("d", { reading: "done" }),
        page("other", { type: "person" }),
        page("plain"),
      ],
      blocks: [
        block("h1", "d", "> q", { at: "1" }),
        block("h2", "d", "> r", { at: "2" }),
        block("x", "u", "> q", { at: "1" }),
      ],
    });
    const items = queueItems(f.ctx);
    expect(items.map((i) => i.slug).sort()).toEqual(["d", "u"]);
    expect(items.find((i) => i.slug === "d")?.highlights).toBe(2);
    expect(items.find((i) => i.slug === "u")?.highlights).toBeUndefined();
  });

  test("the highlight reads are bounded however many articles are done", () => {
    const pages = Array.from({ length: COUNTED_DONE + 30 }, (_, i) =>
      article(`d${i}`, { reading: "done" }),
    );
    const f = fakeCtx({ pages });
    let reads = 0;
    const query = f.ctx.blocks.query.bind(f.ctx.blocks);
    f.ctx.blocks.query = (flt) => {
      reads += 1;
      return query(flt);
    };
    queueItems(f.ctx);
    expect(reads).toBe(COUNTED_DONE);
    reads = 0;
    queueItems(f.ctx, false);
    expect(reads).toBe(0);
  });

  test("metaOf shows only what is known", () => {
    expect(metaOf(item("a"))).toBe("");
    expect(
      metaOf(
        item("a", {
          site: "Example",
          words: 2300,
          state: "reading",
          progress: 40,
        }),
      ),
    ).toBe("Example · 10 min · 40%");
    expect(metaOf(item("a", { state: "done", highlights: 1 }))).toBe(
      "1 highlight",
    );
    expect(
      metaOf(item("a", { state: "done", highlights: 3, progress: 100 })),
    ).toBe("3 highlights");
    expect(metaOf(item("a", { state: "unread", progress: 5 }))).toBe("");
  });
});

describe("text queue", () => {
  const items = [
    item("r", {
      state: "reading",
      progress: 40,
      title: "Being Read",
      site: "Example",
      words: 460,
    }),
    item("u", { title: "Waiting" }),
    item("d", { state: "done", title: "Finished", highlights: 2 }),
  ];

  test("a heading per state, reading first", () => {
    const out = textQueue(groupQueue(items));
    expect(out).toBe(
      [
        "Reading (1)",
        "- Being Read [[r]] · Example · 2 min · 40%",
        "",
        "Unread (1)",
        "- Waiting [[u]]",
        "",
        "Done (1)",
        "- Finished [[d]] · 2 highlights",
      ].join("\n"),
    );
  });

  test("an empty state says so", () => {
    expect(textQueue(groupQueue([]))).toContain("Unread (0)\n(nothing here)");
  });

  test("the view is text when the client draws text", () => {
    const f = fakeCtx({ pages: [article("u", { title: "Waiting" })] });
    const out = queueView(queuePage("text"), f.ctx);
    expect(out?.kind).toBe("text");
    if (out?.kind === "text") {
      expect(out.content).toContain("Reading queue");
      expect(out.content).toContain("- Waiting [[u]]");
    }
  });
});

describe("rich queue", () => {
  const html = (pages = [article("u", { title: "Waiting" })], over = {}) => {
    const f = fakeCtx({ pages, ...over });
    const out = queueView(queuePage("rich"), f.ctx);
    expect(out?.kind).toBe("rich");
    return { f, html: out?.kind === "rich" ? out.html : "" };
  };

  test("a hostile title and site never appear raw", () => {
    const evil = `<script>alert(1)</script>"><img src=x onerror=alert(2)>`;
    const { html: out } = html([
      article("u", { title: evil, site: evil }),
      article("d", { title: evil, reading: "done" }),
    ]);
    expect(out).not.toContain("<script>alert");
    expect(out).not.toContain("<img src=x");
    expect(out).toContain("&lt;script&gt;alert(1)&lt;/script&gt;");
    // The only script element is the plugin's own constant one.
    expect(out.match(/<script>/g)).toHaveLength(1);
  });

  test("a hostile slug reaches the document only through an escaped attribute", () => {
    const slug = `x" onmouseover="alert(1)`;
    const { html: out } = html([article(slug, { title: "T" })]);
    expect(out).not.toContain(`data-slug="${slug}"`);
    expect(out).toContain(`data-slug="x&quot; onmouseover=&quot;alert(1)"`);
  });

  test("no text is interpolated into the script", () => {
    const a = html([article("one", { title: "First" })]).html;
    const b = html([article("two", { title: "Second", reading: "done" })]).html;
    const script = (s: string) =>
      s.slice(s.indexOf("<script>"), s.indexOf("</script>"));
    expect(script(a)).toBe(script(b));
  });

  test("tabs, counts, a progress bar and large targets", () => {
    const { html: out } = html([
      article("r", {
        title: "Being Read",
        reading: "reading",
        progress: "40",
        words: "2300",
        site: "Example",
      }),
      article("d", { title: "Finished", reading: "done" }),
    ]);
    for (const t of ["unread", "reading", "done"])
      expect(out).toContain(`data-tabbtn="${t}"`);
    expect(out).toContain(`<progress max="100" value="40"`);
    expect(out).toContain("Example · 10 min · 40%");
    expect(out).toContain("min-height: 44px");
    expect(out).toContain(`[[r]]`);
    expect(out).toContain("sidebar or search");
  });

  test("the bridge messages name declared commands", () => {
    const { html: out } = html([article("u", { title: "Waiting" })]);
    expect(out).toContain(`type: "outl:command"`);
    for (const cmd of ["set-reading", "done"])
      expect(out).toContain(`data-command="${cmd}"`);
  });

  test("the selected tab is rendered, and defaults to reading, then unread", () => {
    expect(html([article("r", { reading: "reading" })]).html).toContain(
      `<body data-tab="reading">`,
    );
    expect(html([article("u")]).html).toContain(`<body data-tab="unread">`);
  });

  test("a stored tab wins, so a re-render keeps the one the user was on", () => {
    const f = fakeCtx({ pages: [article("r", { reading: "reading" })] });
    f.store.set("queue-tab", "done");
    const out = queueView(queuePage("rich"), f.ctx);
    expect(out?.kind === "rich" && out.html).toContain(
      `<body data-tab="done">`,
    );
    expect(readTab(f.ctx)).toBe("done");
    f.store.set("queue-tab", "<script>");
    expect(readTab(f.ctx)).toBeNull();
  });

  test("a page without a form is drawn rich", () => {
    const f = fakeCtx({ pages: [] });
    expect(queueView(queuePage(), f.ctx)?.kind).toBe("rich");
  });
});

describe("the rich queue document", () => {
  test("opens with the doctype and a bare head, so the host can place its policy", () => {
    const f = fakeCtx({ pages: [] });
    const out = queueView(queuePage(), f.ctx);
    const html = out?.kind === "rich" ? out.html : "";
    expect(html.startsWith("<!doctype html>\n<html>\n<head>")).toBe(true);
    expect(html.indexOf("<head>")).toBeLessThan(html.indexOf("<style>"));
  });
});
