import { describe, expect, test } from "bun:test";
import type { Block, Page } from "@outl/plugin-sdk";
import { collectCards, sourceBlock } from "../src/cards";
import { DEFAULT_CONFIG } from "../src/props";
import { block, page } from "./fake-ctx";

async function collect(blocks: Block[], pages: Page[] = [page("notes")]) {
  const ctx = {
    page: { list: async () => pages },
    blocks: {
      query: async (f: { page?: string; textContains?: string }) =>
        blocks.filter(
          (b) =>
            (f.page === undefined || b.page === f.page) &&
            b.text.toLowerCase().includes(f.textContains ?? ""),
        ),
    },
  };
  return collectCards(ctx as never, DEFAULT_CONFIG);
}

const link = (id: string, slug = "notes", title = slug) =>
  `<div><a href="outl://page/${slug}" data-outl-block="${id}">${title}</a></div>`;

describe("which blocks are cards", () => {
  test("tagged ones on a live page, and nothing else", async () => {
    const cards = await collect(
      [
        block("a", "yes #card"),
        block("b", "no tag"),
        block("c", "a pack of #cards"),
        block("d", "in the trash #card", { page: "" }),
        block("e", "not written yet #card", { page: "tpl" }),
        block("f", "#card"),
      ],
      [page("notes"), page("tpl", { Template: "vocab" })],
    );
    expect(cards.map((c) => c.block)).toEqual(["a"]);
  });
});

describe("what a card says", () => {
  test("the block is the front, its untagged children are the back", async () => {
    const [card] = await collect([
      block("a", "What is ownership? #card/rust", { props: { priority: "high" } }),
      block("b", "One owner per value", { parent: "a", props: { source: "book" } }),
      block("c", "Dropped at the end of its scope", { parent: "a" }),
      block("d", "not < a child"),
    ]);
    expect(card).toMatchObject({ cloze: false, title: "What is ownership?" });
    expect(card?.front).toBe("What is ownership?");
    expect(card?.back).toBe(
      `<div>One owner per value</div><div>Dropped at the end of its scope</div>${link("a")}`,
    );
  });

  test("children come by id, whatever order the host answers in", async () => {
    const blocks = [
      block("a", "steps #card"),
      ...["1", "2", "3", "4"].map((n) => block(`b${n}`, `step ${n}`, { parent: "a" })),
    ];
    const [forward] = await collect(blocks);
    const [backward] = await collect([...blocks].reverse());
    expect(forward?.back).toStartWith(
      "<div>step 1</div><div>step 2</div><div>step 3</div><div>step 4</div>",
    );
    expect(backward?.back).toBe(forward!.back);
  });

  test("deeper levels are nested lists, empty bullets are dropped", async () => {
    const [card] = await collect([
      block("a", "tree #card"),
      block("b", "branch", { parent: "a" }),
      block("c", "leaf #card/sub", { parent: "b" }),
      block("d", "", { parent: "a" }),
    ]);
    expect(card?.back).toBe(`<div>branch<ul><li>leaf</li></ul></div>${link("a")}`);
  });

  test("a tagged child is a card too", async () => {
    const cards = await collect([
      block("a", "outer #card"),
      block("b", "inner #card", { parent: "a" }),
      block("c", "answer", { parent: "b" }),
    ]);
    expect(cards.map((c) => c.title)).toEqual(["outer", "inner"]);
  });

  test("only the block's own text makes a cloze", async () => {
    const cards = await collect([
      block("a", "plain #card"),
      block("b", "see ==this==", { parent: "a" }),
      block("c", "the ==capital== #card"),
    ]);
    expect(cards.map((c) => c.cloze)).toEqual([false, true]);
  });

  test("the link names the page, Hangul and quotes included", async () => {
    const [card] = await collect(
      [block("a", "질문 #card", { page: "한국어-문법" })],
      [page("한국어-문법", undefined, 'A "B" <C>')],
    );
    expect(card?.back).toBe(link("a", "한국어-문법", "A &quot;B&quot; &lt;C&gt;"));
    expect(sourceBlock([card!.front, card!.back])).toBe("a");
    expect(sourceBlock(["<a href='outl://page/x'>mine</a>"])).toBeUndefined();
  });
});

describe("deck", () => {
  const deck = async (text: string, props?: Record<string, string>) =>
    (await collect([block("a", text)], [page("notes", props)]))[0]?.deck;

  test("the page wins over the tag, the tag over the default", async () => {
    expect(await deck("q #card/rust", { "anki-deck": "Work" })).toBe("Work");
    expect(await deck("q #card/rust")).toBe("rust");
    expect(await deck("q #card")).toBe("outl");
  });

  test("levels become subdecks, blank ones are not levels", async () => {
    expect(await deck("q #card/lang/日本語")).toBe("lang::日本語");
    expect(await deck("q", {})).toBeUndefined();
    expect(await deck("q #card", { "Anki-Deck": " Lang :: 日本語 " })).toBe("Lang::日本語");
    expect(await deck("q #card/", { "anki-deck": "::" })).toBe("outl");
    expect(await deck("q #card #card/late")).toBe("late");
  });
});
