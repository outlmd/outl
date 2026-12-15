/**
 * Synchronous reads shared by the modules, and the journal's single line.
 *
 * The SDK types every read as a `Promise`, but the real runtime answers from
 * the turn snapshot, so inside a sync page view a read is a plain value. These
 * helpers take the plain value and treat a thenable (a host that really is
 * async) as "nothing there" instead of iterating a Promise.
 *
 * The journal gets exactly one block per finished article, written when the
 * article becomes `done`. Nothing is written on capture or on progress.
 */

import type { Block, Page, PluginContext } from "@outl/plugin-sdk";
import { isHighlight } from "./props";

function isThenable(v: unknown): boolean {
  return (
    v !== null &&
    typeof v === "object" &&
    typeof (v as { then?: unknown }).then === "function"
  );
}

/** `ctx.page.list()` as a plain array; empty when the host answers asynchronously. */
export function listPages(ctx: Pick<PluginContext, "page">): Page[] {
  const v: unknown = ctx.page.list();
  return !isThenable(v) && Array.isArray(v) ? (v as Page[]) : [];
}

/** Every block of one page, as a plain array (empty when the read is not synchronous). */
export function pageBlocks(
  ctx: Pick<PluginContext, "blocks">,
  slug: string,
): Block[] {
  const v: unknown = ctx.blocks.query({ page: slug });
  return !isThenable(v) && Array.isArray(v) ? (v as Block[]) : [];
}

/** The blocks of a page that are highlights: a `> ` quote with a readable `at::`. */
export function highlightsOf(blocks: readonly Block[]): Block[] {
  return blocks.filter(isHighlight);
}

const LINE_START = "Finished reading ";

/**
 * The journal line. It links the article by its **slug**: `[[slug]]` is the
 * "literal slug match" step of the reference ladder, so it reaches the page
 * even though the page's `title::` is the article's own title. `[[Title]]`
 * would go through the slugified and case-insensitive title steps, where a
 * short title can land on some other page.
 */
export function doneLine(slug: string, highlights: number): string {
  const n =
    highlights === 0
      ? "no highlights"
      : highlights === 1
        ? "1 highlight"
        : `${highlights} highlights`;
  return `${LINE_START}[[${slug}]] (${n})`;
}

/**
 * Write the done line on today's journal unless today already has it, so a
 * replayed command or a done, reading, done round trip on one day adds nothing.
 * Returns whether a block was written.
 */
export function logDone(ctx: PluginContext, slug: string): boolean {
  const today = ctx.page.today();
  const link = `[[${slug}]]`;
  const there = pageBlocks(ctx, today).some(
    (b) => b.text.startsWith(LINE_START) && b.text.includes(link),
  );
  if (there) return false;
  const count = highlightsOf(pageBlocks(ctx, slug)).length;
  void ctx.page.appendTree(today, [{ text: doneLine(slug, count) }]);
  return true;
}
