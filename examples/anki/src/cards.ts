/**
 * Workspace to cards: which blocks are cards, and what each one says.
 */

import type { Block, BlockId, Page, PluginContext } from "@outl/plugin-sdk";
import {
  cardTags,
  escapeHtml,
  frontHtml,
  storedForm,
  stripCardTags,
  toHtml,
} from "./markup";
import { K, prop, type Config } from "./props";

export interface Card {
  block: BlockId;
  page: string;
  /** The block's `anki-id::` as written, `""` when it has none. */
  ankiId: string;
  /** The front as the user typed it, for messages. */
  title: string;
  deck: string;
  cloze: boolean;
  /** Field HTML. */
  front: string;
  back: string;
}

type Children = Map<BlockId, Block[]>;

/** Every card of the workspace, in a stable order. */
export async function collectCards(
  ctx: Pick<PluginContext, "blocks" | "page">,
  config: Config,
): Promise<Card[]> {
  const pages = new Map<string, Page>();
  for (const page of await ctx.page.list()) {
    if (prop(page.props, K.template) === "") pages.set(page.slug, page);
  }

  // The filter narrows by substring and knows nothing about tags. A block in
  // the trash has no page, and one with nothing but the tag is still being typed.
  const found = inOrder(await ctx.blocks.query({ textContains: "#card" }));
  const tagged = found.flatMap((block) => {
    const page = pages.get(block.page);
    const title = stripCardTags(block.text);
    return page && title !== "" && cardTags(block.text).length > 0
      ? [{ block, page, title }]
      : [];
  });

  // A child carries no tag, so it takes a second read, by page.
  const children: Children = new Map();
  for (const slug of new Set(tagged.map(({ page }) => page.slug))) {
    for (const b of inOrder(await ctx.blocks.query({ page: slug }))) {
      if (b.parent === null) continue;
      const siblings = children.get(b.parent);
      if (siblings) siblings.push(b);
      else children.set(b.parent, [b]);
    }
  }

  return tagged.map(({ block, page, title }) => {
    const { html, cloze } = frontHtml(title);
    return {
      block: block.id,
      page: page.slug,
      ankiId: prop(block.props, K.ankiId),
      title,
      deck: deckOf(block, page, config),
      cloze,
      front: storedForm(html),
      back: storedForm(backHtml(block, page, children)),
    };
  });
}

/**
 * Blocks by id, oldest first.
 *
 * `query` answers in no particular order and a `Block` has no position, so this
 * is the one order that is the same on every run. It is the page order for
 * blocks typed one after the other, and not for blocks that were moved,
 * imported or pasted.
 */
function inOrder(blocks: readonly Block[]): Block[] {
  return [...blocks].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

/** The page's `anki-deck::`, then the tag's subdeck, then the default. */
function deckOf(block: Block, page: Page, config: Config): string {
  const fromTag = cardTags(block.text).map((name) => deckName(name.split("/")));
  return (
    [deckName(prop(page.props, K.deck).split("::")), ...fromTag].find(
      (deck) => deck !== "",
    ) ?? config.defaultDeck
  );
}

/** A deck name without its empty levels, which Anki would call "blank". */
function deckName(levels: readonly string[]): string {
  return levels
    .map((level) => level.trim())
    .filter((level) => level !== "")
    .join("::");
}

/** The children, one per line with their own children as lists, then the link to the page. */
function backHtml(block: Block, page: Page, children: Children): string {
  const lines = (children.get(block.id) ?? [])
    .map((child) => blockHtml(child, children))
    .filter((html) => html !== "")
    .map((html) => `<div>${html}</div>`);
  return lines.join("") + sourceLink(block, page);
}

function blockHtml(block: Block, children: Children): string {
  const items = (children.get(block.id) ?? [])
    .map((child) => blockHtml(child, children))
    .filter((html) => html !== "")
    .map((html) => `<li>${html}</li>`);
  const list = items.length > 0 ? `<ul>${items.join("")}</ul>` : "";
  return toHtml(stripCardTags(block.text)) + list;
}

/**
 * The attribute that says which block a note came from.
 *
 * It is what finds a note again when the id never reached the block: a lost
 * reply, a write the host skipped, a second device. The `href` stays the page
 * link, because outl has no link to a block.
 */
export const BLOCK_ATTRIBUTE = "data-outl-block";

function sourceLink(block: Block, page: Page): string {
  const href = escapeHtml(`outl://page/${page.slug}`);
  return `<div><a href="${href}" ${BLOCK_ATTRIBUTE}="${block.id}">${escapeHtml(page.title)}</a></div>`;
}

/** The block a note's fields point back to, `undefined` for a note this plugin did not write. */
export function sourceBlock(fields: Iterable<string>): BlockId | undefined {
  for (const html of fields) {
    const found = new RegExp(`${BLOCK_ATTRIBUTE}="([^"]+)"`).exec(html);
    if (found) return found[1];
  }
  return undefined;
}
