/**
 * The queue frame script, executed for real in happy-dom (see `dom.ts`).
 *
 * The pages are the demo workspace's articles plus a few of our own so every
 * tab holds more than one item. Posts are replayed through the real command
 * handlers at the end, to prove the frame and the host agree on the arguments.
 */

import { afterEach, describe, expect, test } from "bun:test";
import type { PageViewPage, PluginContext } from "@outl/plugin-sdk";
import { registerCommands } from "../src/commands";
import { queueView } from "../src/queue";
import { DEMO, Frame, declaredCommands, demoProps, type Posted } from "./dom";
import { fakeCtx, page } from "./fake-ctx";
import { readdirSync } from "node:fs";

const DECLARED = declaredCommands();

const demoPages = () =>
  readdirSync(`${DEMO}/pages`)
    .map((n) => n.replace(/\.md$/, ""))
    .filter((slug) => demoProps(slug).type === "article")
    .map((slug) => page(slug, demoProps(slug), demoProps(slug).title ?? slug));

const extra = [
  page("unread-three", { type: "article", reading: "unread", title: "Unread Three", saved: "2026-11-20" }),
  page("unread-two", {
    type: "article",
    reading: "unread",
    title: "Unread Two",
    saved: "2026-12-01",
    words: "900",
  }),
  page("reading-two", {
    type: "article",
    reading: "reading",
    progress: "30",
    title: "Reading Two",
    saved: "2026-12-02",
    words: "1500",
  }),
  page("done-two", {
    type: "article",
    reading: "done",
    progress: "100",
    title: "Done Two",
    saved: "2026-11-01",
  }),
];

const queuePage: PageViewPage = {
  slug: "reading-queue",
  title: "reading-queue",
  kind: "page",
  props: { type: "reading-queue" },
  blocks: [],
  form: "rich",
};

function open(
  pages = [...demoPages(), ...extra],
  store: Record<string, unknown> = {},
) {
  const fake = fakeCtx({ pages });
  for (const [k, v] of Object.entries(store)) fake.store.set(k, v);
  const out = queueView(queuePage, fake.ctx);
  if (out === null || out.kind !== "rich")
    throw new Error("expected a rich view");
  return { fake, frame: new Frame(out.html) };
}

let f: Frame;
afterEach(() => expect(f.errors).toEqual([]));

/** The slugs listed in the visible panel, top to bottom. */
const visible = (fr: Frame) =>
  fr
    .all("[data-panel]:not([hidden]) .item")
    .map((e) => e.getAttribute("data-slug"));
const focused = (fr: Frame) =>
  fr
    .all("[data-panel]:not([hidden]) .item.focused").map((e) => e.getAttribute("data-slug"));
const tab = (fr: Frame) =>
  fr
    .all("[data-tabbtn][aria-selected=true]")
    .map((e) => e.getAttribute("data-tabbtn"));

function wellFormed(posts: readonly Posted[]): void {
  for (const p of posts) {
    expect(p.type).toBe("outl:command");
    expect(DECLARED).toContain(p.command);
    expect(Buffer.byteLength(JSON.stringify(p.args))).toBeLessThan(16 * 1024);
  }
}

describe("harness", () => {
  test("an error thrown in the frame is seen, so an empty errors list means something", () => {
    ({ frame: f } = open());
    f.doc.addEventListener("keydown", () => {
      throw new Error("boom");
    });
    f.key("j");
    expect(f.errors.join("\n")).toContain("boom");
    f.errors.length = 0;
  });
});

describe("start", () => {
  test("the script runs: the first item of the open tab is focused, nothing is posted", () => {
    ({ frame: f } = open());
    expect(tab(f)).toEqual(["reading"]);
    expect(f.doc.body.dataset.tab).toBe("reading");
    const list = visible(f);
    expect(list.length).toBeGreaterThan(1);
    expect(focused(f)).toEqual([list[0] as string]);
    expect(
      f
        .all("[data-panel]:not([hidden])")
        .map((e) => e.getAttribute("data-panel")),
    ).toEqual(["reading"]);
    f.advance(5000);
    expect(f.posts).toEqual([]);
  });

  test("the stored tab is the one that opens", () => {
    ({ frame: f } = open(undefined, { "queue-tab": "done" }));
    expect(tab(f)).toEqual(["done"]);
    expect(
      visible(f).every(
        (s) =>
          s?.startsWith("done") || s === "what-a-good-index-card-remembers",
      ),
    ).toBe(true);
  });
});

describe("keyboard", () => {
  test("j and k move the focus down and up the visible list and clamp; the arrows do the same", () => {
    ({ frame: f } = open());
    const list = visible(f) as string[];
    expect(list.length).toBeGreaterThanOrEqual(2);
    f.key("j");
    expect(focused(f)).toEqual([list[1] as string]);
    expect(f.doc.activeElement?.getAttribute("data-slug")).toBe(
      list[1] as string,
    );
    f.key("k");
    expect(focused(f)).toEqual([list[0] as string]);
    f.key("k");
    expect(focused(f)).toEqual([list[0] as string]);
    for (let i = 0; i < list.length + 3; i++) f.key("ArrowDown");
    expect(focused(f)).toEqual([list.at(-1) as string]);
    f.key("ArrowUp");
    expect(focused(f)).toEqual([list.at(-2) as string]);
    expect(f.posts).toEqual([]);
  });

  test("handled keys are prevented, others and modified keys are not", () => {
    ({ frame: f } = open());
    expect(f.key("j").defaultPrevented).toBe(true);
    expect(f.key("r").defaultPrevented).toBe(true);
    expect(f.key("x").defaultPrevented).toBe(false);
    expect(f.key("j", f.doc, { ctrlKey: true }).defaultPrevented).toBe(false);
    expect(f.key("r", f.doc, { metaKey: true }).defaultPrevented).toBe(false);
  });

  test("r, u and d post the right command with the page of the focused item and the tab", () => {
    ({ frame: f } = open(undefined, { "queue-tab": "unread" }));
    const list = visible(f) as string[];
    f.key("j");
    const slug = list[1] as string;
    f.key("r");
    f.key("d");
    expect(f.take()).toEqual([
      {
        type: "outl:command",
        command: "set-reading",
        args: { page: slug, tab: "unread", state: "reading" },
      },
      {
        type: "outl:command",
        command: "done",
        args: { page: slug, tab: "unread" },
      },
    ]);
  });

  test("u posts unread for a reading item, and nothing for an item that is already there", () => {
    ({ frame: f } = open());
    expect(tab(f)).toEqual(["reading"]);
    const slug = focused(f)[0] as string;
    f.key("r"); // already being read
    expect(f.posts).toEqual([]);
    f.key("u");
    expect(f.posts).toEqual([
      {
        type: "outl:command",
        command: "set-reading",
        args: { page: slug, tab: "reading", state: "unread" },
      },
    ]);
    ({ frame: f } = open(undefined, { "queue-tab": "unread" }));
    f.key("u");
    expect(f.posts).toEqual([]);
    ({ frame: f } = open(undefined, { "queue-tab": "done" }));
    f.key("d");
    expect(f.posts).toEqual([]);
    f.key("r");
    expect(f.posts.map((p) => [p.command, p.args.state])).toEqual([
      ["set-reading", "reading"],
    ]);
  });

  test("the keys act on the item the focus moved to, after j and k", () => {
    ({ frame: f } = open(undefined, { "queue-tab": "unread" }));
    const list = visible(f) as string[];
    expect(list.length).toBeGreaterThanOrEqual(3);
    f.key("j");
    f.key("j");
    f.key("k");
    f.key("d");
    expect(f.posts[0]?.args.page).toBe(
      list[1] as string,
    );
  });

  test("an empty tab: movement and actions do nothing and throw nothing", () => {
    const { frame } = open([
      page("only", { type: "article", reading: "unread" }),
    ]);
    f = frame;
    expect(tab(f)).toEqual(["unread"]);
    f.click(f.$("[data-tabbtn=done]"));
    expect(visible(f)).toEqual([]);
    for (const k of ["j", "k", "ArrowDown", "r", "u", "d"]) f.key(k);
    expect(f.posts).toEqual([]);
    expect(f.$("[data-panel=done] .empty").textContent).toContain(
      "Nothing finished",
    );
    f.key("ArrowLeft"); // reading, empty too
    f.key("ArrowLeft");
    expect(focused(f)).toEqual(["only"]);
  });

  test("an empty tab does not leave the focus out of range once the user comes back", () => {
    ({ frame: f } = open([
      page("a", { type: "article", reading: "unread" }),
      page("b", { type: "article", reading: "unread" }),
    ]));
    f.key("j");
    f.key("j");
    f.key("j");
    expect(focused(f)).toEqual(["b"]);
    f.click(f.$("[data-tabbtn=done]"));
    f.key("j");
    f.click(f.$("[data-tabbtn=unread]"));
    expect(focused(f)).toEqual(["a"]);
    f.key("d");
    expect(f.posts[0]?.args.page).toBe("a");
  });
});

describe("tabs", () => {
  test("clicking a tab shows its panel only, selects its button and focuses its first item", () => {
    ({ frame: f } = open());
    f.click(f.$("[data-tabbtn=done]"));
    expect(tab(f)).toEqual(["done"]);
    expect(f.doc.body.dataset.tab).toBe("done");
    expect(
      f
        .all("[data-panel]:not([hidden])")
        .map((e) => e.getAttribute("data-panel")),
    ).toEqual(["done"]);
    expect(focused(f)).toEqual([visible(f)[0] as string]);
    f.click(f.$("[data-tabbtn=unread]"));
    expect(tab(f)).toEqual(["unread"]);
    expect(
      f.all("[data-tabbtn]").map((b) => b.getAttribute("aria-selected")),
    ).toEqual(["true", "false", "false"]);
    expect(f.posts).toEqual([]);
  });

  test("the arrows cycle through the tabs both ways", () => {
    ({ frame: f } = open());
    expect(tab(f)).toEqual(["reading"]);
    f.key("ArrowRight");
    expect(tab(f)).toEqual(["done"]);
    f.key("ArrowRight");
    expect(tab(f)).toEqual(["unread"]);
    f.key("ArrowLeft");
    expect(tab(f)).toEqual(["done"]);
    f.key("ArrowLeft");
    f.key("ArrowLeft");
    expect(tab(f)).toEqual(["unread"]);
    f.key("ArrowLeft");
    expect(tab(f)).toEqual(["done"]);
  });

  test("what a key posts names the tab the user is on", () => {
    ({ frame: f } = open());
    f.key("ArrowRight"); // done
    f.key("u");
    f.key("ArrowRight"); // unread
    f.advance(1);
    f.key("d");
    expect(f.posts.map((p) => [p.command, p.args.tab])).toEqual([
      ["set-reading", "done"],
      ["done", "unread"],
    ]);
  });
});

describe("buttons", () => {
  test("each button posts its command for its own item, with the state it carries", () => {
    ({ frame: f } = open(undefined, { "queue-tab": "unread" }));
    const items = f.all("[data-panel=unread] .item");
    const item = items[1] as Element;
    const slug = item.getAttribute("data-slug");
    const [start, done] = Array.from(item.querySelectorAll("button"));
    expect(start?.textContent).toBe("Start");
    f.click(start as Element);
    f.click(done as Element);
    expect(f.take()).toEqual([
      {
        type: "outl:command",
        command: "set-reading",
        args: { page: slug, tab: "unread", state: "reading" },
      },
      {
        type: "outl:command",
        command: "done",
        args: { page: slug, tab: "unread" },
      },
    ]);
  });

  test("done items offer Read again and Unread", () => {
    ({ frame: f } = open(undefined, { "queue-tab": "done" }));
    const item = f.$("[data-panel=done] .item");
    const labels = Array.from(item.querySelectorAll("button")).map(
      (b) => b.textContent,
    );
    expect(labels).toEqual(["Read again", "Unread"]);
    f.click(item.querySelectorAll("button")[1] as Element);
    expect(f.posts[0]?.args).toEqual({
      page: item.getAttribute("data-slug"),
      tab: "done",
      state: "unread",
    });
  });

  test("a click that is not on a button posts nothing", () => {
    ({ frame: f } = open());
    f.click(f.$(".item .title"));
    f.click(f.$("h1"));
    expect(f.posts).toEqual([]);
  });

  test("a slug that needs escaping in HTML reaches the host untouched", () => {
    const slug = `odd "slug" <b>&amp; more`;
    ({ frame: f } = open([page(slug, { type: "article", reading: "unread" })]));
    f.key("d");
    expect(f.posts[0]?.args.page).toBe(slug);
    expect(f.all("b")).toEqual([]);
  });
});

describe("contract with the command handlers", () => {
  test("every post of the frame is registered, accepted and changes what it should", () => {
    const { fake, frame } = open(undefined, { "queue-tab": "unread" });
    f = frame;
    registerCommands(fake.ctx as PluginContext);
    const first = visible(f)[0] as string;
    f.key("r"); // unread -> reading
    f.key("ArrowRight"); // done tab (cycle: unread -> reading -> done)
    f.key("ArrowRight");
    f.key("u");
    const posts = f.take();
    wellFormed(posts);
    expect(posts.map((p) => p.command)).toEqual(["set-reading", "set-reading"]);
    for (const p of posts) fake.handlers.get(p.command)?.(p.args);
    expect(fake.notes).toEqual([]);
    expect(fake.writes).toContainEqual({
      op: "setProp",
      slug: first,
      key: "reading",
      value: "reading",
    });
    expect(fake.store.get("queue-tab")).toBe("done");
  });
});
