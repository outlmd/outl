import { Show } from "solid-js";

import type { BlockNode } from "@outl/shared/api/types";
import { detectFence } from "@outl/shared/highlight";
import {
  BlockProperties,
  EmbeddedSubtree,
  MarkdownInline,
  MarkdownTable,
  splitHeading,
  splitQuote,
  stripHeadingFromTokens,
  stripQuoteFromTokens,
  type HeadingLevel,
} from "@outl/shared/markdown";
import { embedOnlyHandle, pageEmbedOnlyName } from "@outl/shared/outline";

import { appState, setAppState } from "../lib/store";
import type { BodyCallbacks } from "./block-callbacks";
import { CodeFenceView } from "./CodeFenceView";
import { PropertyEditor } from "./PropertyEditor";

const HEADING_CLASS: Record<HeadingLevel, string> = {
  1: "text-[1.6em] font-semibold leading-tight",
  2: "text-[1.4em] font-semibold leading-tight",
  3: "text-[1.2em] font-semibold leading-tight",
  4: "text-[1.1em] font-semibold leading-tight",
  5: "text-[1em] font-semibold leading-tight",
  6: "text-[0.9em] font-semibold leading-tight",
};

/**
 * The block's `key:: value` line, under whatever its text renders as.
 *
 * Its own component because every shape needs it: the fence and table
 * branches used to `return` before reaching it, so a block whose text
 * was a table or a code fence showed none of its properties, had no
 * "Add property" button, and ignored `AddProperty` (issue #742). The
 * properties are the block's, not the prose's.
 *
 * `remind::` and friends were invisible once for the same reason: the
 * chord wrote the rule and the block looked untouched. Clicking a chip
 * opens the rule for editing.
 *
 * A host with no `onSetProperty` (a backlink row) gets the shared
 * read-only line instead, with no `onOpen`, so nothing on it pretends
 * to be editable: an editor whose commit goes nowhere repaints the
 * chip as if the write had landed.
 */
function BlockPropertiesLine(props: {
  block: BlockNode;
  cb: BodyCallbacks;
  /** A fence or a table: its first line is chrome, so the `+` floats
   *  over its last one instead. See `PropertyEditor`'s `addAnchor`. */
  chromeFirstLine?: boolean;
}) {
  return (
    <Show
      when={props.cb.onSetProperty}
      fallback={
        <BlockProperties
          properties={props.block.properties}
          tokens={props.block.property_tokens}
          onRefClick={props.cb.onRefClick}
        />
      }
    >
      {(setProperty) => (
        <PropertyEditor
          properties={props.block.properties}
          tokens={props.block.property_tokens}
          onRefClick={props.cb.onRefClick}
          onCommit={(key, value) => setProperty()(props.block.id, key, value)}
          onError={(msg) => setAppState("lastError", msg)}
          addOpen={appState.addPropertyBlockId === props.block.id}
          addAnchor={props.chromeFirstLine ? "last-line" : "first-line"}
          onAddOpenChange={(open) => {
            if (!open) {
              setAppState("addPropertyBlockId", null);
            }
          }}
          chipClass="rounded bg-(--color-outl-fg)/8 px-1.5 py-0.5 text-xs opacity-70 hover:opacity-100"
          inputClass="rounded border border-(--color-outl-accent)/50 bg-(--color-outl-bg) px-1.5 py-0.5 text-xs outline-none"
        />
      )}
    </Show>
  );
}

/**
 * A block in read mode — the rendered half of a row.
 *
 * One of four shapes, decided by what the backend says the block *is*,
 * never by anything this file re-parses:
 *
 * 1. a fenced code block → `<CodeFenceView />` (`detectFence`);
 * 2. a markdown table → `<MarkdownTable />` (`block.table`, issue #329);
 * 3. nothing but an embed → the prose line plus the resolved subtree
 *    beneath it (`embedOnlyHandle` for `!((blk-…))`,
 *    `pageEmbedOnlyName` for `![[page]]`);
 * 4. ordinary prose → `<MarkdownInline />` over the backend's tokens.
 *
 * The branches are flat, not nested, because they are mutually
 * exclusive and each one answers "what did the user write here". The
 * blockquote chrome is deliberately *not* here — it wraps this
 * component one level up, in `<BlockRow />`, so the outline bullet
 * stays outside the quote.
 *
 * Every shape routes a click back through the same `onStartEdit`: a
 * table has no cell editor, and a fence has no fence editor. Editing
 * anything means editing the raw markdown.
 *
 * Every shape also ends in the same `<BlockPropertiesLine />`: the
 * shape is what the text renders as, and a block's properties are not
 * part of its text.
 *
 * Mounted by an outline row and by a backlink row (`<BacklinkRow />`),
 * which is why it asks for {@link BodyCallbacks} and not the whole
 * row contract: one renderer, so a backlink can never draw a block
 * differently from the page it lives on.
 */
export function BlockBody(props: {
  block: BlockNode;
  cb: BodyCallbacks;
  /** Enter edit mode on this block. One handler for every "edit this"
   *  affordance — the fence's Edit button, a click on a table, a click
   *  on prose. */
  onStartEdit: () => void;
}) {
  const fence = detectFence(props.block.text);
  if (fence) {
    return (
      <>
        <CodeFenceView
          blockId={props.block.id}
          language={fence.language}
          body={fence.body}
          onEdit={props.onStartEdit}
          onRun={() => props.cb.onRunCodeBlock(props.block.id)}
          onOpenPage={props.cb.onOpenPage}
          onRefClick={props.cb.onRefClick}
          onLinkClick={props.cb.onLinkClick}
        />
        <BlockPropertiesLine block={props.block} cb={props.cb} chromeFirstLine />
      </>
    );
  }
  if (props.block.table) {
    // Fence-branch shape: the backend decided it is a table, and a
    // click edits the raw markdown (no cell editor, by design —
    // issue #329).
    return (
      <>
        <MarkdownTable
          table={props.block.table}
          variant="inline"
          onRefClick={props.cb.onRefClick}
          onBlockRefClick={props.cb.onBlockRefClick}
          onTagClick={props.cb.onTagClick}
          onLinkClick={props.cb.onLinkClick}
          embeds={appState.embeds}
          pageEmbeds={appState.pageEmbeds}
          onEdit={props.onStartEdit}
        />
        <BlockPropertiesLine block={props.block} cb={props.cb} chromeFirstLine />
      </>
    );
  }
  // The quote chrome lives on the wrapper a level up, and a heading is
  // drawn by the text element below: strip both markers, quote first,
  // so neither one double-paints. Accessors, so an edit to a mounted
  // block is picked up.
  const quote = () => splitQuote(props.block.text);
  const heading = () => splitHeading(quote().body);
  const renderedTokens = () => {
    const unquoted = quote().quoted
      ? stripQuoteFromTokens(props.block.tokens)
      : props.block.tokens;
    return unquoted && heading().level
      ? stripHeadingFromTokens(unquoted)
      : unquoted;
  };
  const hasContent = () => heading().body.length > 0;
  const headingClass = () => {
    const level = heading().level;
    if (!level) return "";
    // A DONE heading keeps the dimmer colour it inherits from the row.
    const dim =
      level === 6 && props.block.todo !== "DONE"
        ? " text-(--color-outl-fg-dim)"
        : "";
    return ` ${HEADING_CLASS[level]}${dim}`;
  };
  // When the block is *only* an embed (`!((blk-…))` with no surrounding
  // prose), expand the resolved source subtree below the `↳ text` line —
  // read-only, mirroring the TUI's child expansion.
  // Accessors, not consts. A Solid component body runs once and is not
  // a tracking scope, so `const x = appState.embeds[h]` captures
  // whatever the map held at mount and never updates — and the resolve
  // these read lands a round-trip *after* the page is on screen, while
  // `setOutline` reconciles on id and keeps the row. Read as a const,
  // the expansion appeared only if the map happened to be warm already
  // (a navigation back to a page resolved earlier).
  const embedded = () => {
    const handle = embedOnlyHandle(props.block.tokens);
    return handle ? appState.embeds[handle] : undefined;
  };
  // Same rule one level up: a block that is *only* `![[page]]` expands
  // that page's top-level blocks. Through the same `<EmbeddedSubtree />`
  // the block embed uses, so the two transclusions can't drift apart.
  const pageEmbedded = () => {
    const name = pageEmbedOnlyName(props.block.tokens);
    return name ? appState.pageEmbeds[name] : undefined;
  };
  return (
    <>
      <div
        class={`outl-selectable cursor-text whitespace-pre-wrap break-words${headingClass()}`}
        role={heading().level ? "heading" : undefined}
        aria-level={heading().level ?? undefined}
        onClick={props.onStartEdit}
        data-find-body={props.block.id}
      >
        <Show
          when={renderedTokens()?.length}
          fallback={
            <Show
              when={hasContent()}
              fallback={
                // An empty block is an empty line, not a form field: no
                // grey "Click to add text…". A zero-width space keeps
                // one line box, so the row stays a line tall and a
                // click on it still lands in `onStartEdit`.
                <span aria-hidden="true" data-empty-line="">
                  {"\u200b"}
                </span>
              }
            >
              <span>{heading().body}</span>
            </Show>
          }
        >
          <MarkdownInline
            tokens={renderedTokens()}
            variant="inline"
            blockAssets
            onRefClick={props.cb.onRefClick}
            onBlockRefClick={props.cb.onBlockRefClick}
            onTagClick={props.cb.onTagClick}
            onLinkClick={props.cb.onLinkClick}
            embeds={appState.embeds}
            pageEmbeds={appState.pageEmbeds}
          />
        </Show>
      </div>
      <BlockPropertiesLine block={props.block} cb={props.cb} />
      <Show when={embedded()?.children?.length}>
        <EmbeddedSubtree
          nodes={embedded()!.children}
          embeds={appState.embeds}
          pageEmbeds={appState.pageEmbeds}
        />
      </Show>
      {/* Nothing is drawn until the resolve answers with rows, and the
          title line above never leaves the page: a page embed landing
          after the first paint is its own section with its own
          placeholder (the literal `![[name]]`), which is the
          `lateSectionVisible` rule reduced to `count > 0` — a page
          embed has no empty state worth keeping. */}
      <Show when={pageEmbedded()?.blocks?.length}>
        <EmbeddedSubtree
          nodes={pageEmbedded()!.blocks}
          embeds={appState.embeds}
          pageEmbeds={appState.pageEmbeds}
        />
      </Show>
    </>
  );
}
