import { Show, type JSX } from "solid-js";
import type { BlockNode } from "@outl/shared/api/types";
import type { BlockRefClickHandler, EmbedMap, PageEmbedMap } from "@outl/shared/markdown";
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
import { DiagramFence, chooseFence, diagramsMode } from "@outl/shared/diagram";
import { HighlightedCode, detectFence } from "@outl/shared/highlight";
import { transformerFor } from "@outl/shared/plugins/transformer-registry";
import { pageEmbedOnlyName } from "@outl/shared/outline";
import { openImageViewer } from "../lib/image-viewer";
import { PluginFence } from "./PluginFence";

/** Size and leading per heading level. Prose keeps the block leading. */
const HEADING_CLASS: Record<HeadingLevel, string> = {
  1: "text-title1 font-semibold leading-tight",
  2: "text-title2 font-semibold leading-tight",
  3: "text-title3 font-semibold leading-tight",
  4: "text-body font-semibold leading-tight",
  5: "text-callout font-semibold leading-tight",
  6: "text-subheadline font-semibold leading-tight",
};

export interface BlockReadBodyProps {
  block: BlockNode;
  /** RFC 0254 phase 3 — while a range selection is active every
   *  handler below is withheld, so a tap extends the range instead of
   *  following a ref (see the body). */
  selectionMode?: boolean;
  onRefClick?: (target: string) => void;
  /** Follow a resolved `((blk-…))` ref or `!((blk-…))` embed to its source. */
  onBlockRefClick?: BlockRefClickHandler;
  onTagClick?: (tag: string) => void;
  /** External `[label](url)` link tap — opens in the system browser. */
  onLinkClick?: (href: string) => void;
  /** Open the properties sheet on this block. Omit and the attribute
   *  line is inert text, which is what a backlink row passes. */
  onOpenProperties?: (blockId: string) => void;
  /** Resolved `((blk-…))` / `!((blk-…))` sources, keyed by handle. */
  embeds?: EmbedMap;
  /** Resolved `![[page]]` targets, keyed by the name as written. */
  pageEmbeds?: PageEmbedMap;
}

/**
 * A block in **read mode**: what the outline row shows when it is not
 * being edited, and what a "Linked from" row shows for the block it
 * cites.
 *
 * One component for both on purpose. The backlink row used to carry
 * its own "table, else inline tokens" renderer, so a fence, a quote,
 * several lines, the property line and a page embed all came out
 * differently there than on the block's own page.
 * `BacklinksSection.parity.test.ts` keeps it that way.
 *
 * The blockquote chrome is **not** here: it wraps this one level up
 * (`<QuoteWrap>` in `BlockBody` and in the backlink row), so the
 * bullet stays outside the quote. Nothing here starts an edit either —
 * a tap that no child consumed bubbles to the host's own handler.
 */
export function BlockReadBody(props: BlockReadBodyProps): JSX.Element {
  /** Top-level blocks of the page this block transcludes, when the
   *  block is nothing but a `![[page]]` embed. An accessor, not a
   *  const: both `props.block` and `props.pageEmbeds` change under us,
   *  and a prop read once at first render freezes (root `CLAUDE.md`
   *  anti-patterns). */
  const pageEmbedBlocks = (): BlockNode[] | undefined => {
    const name = pageEmbedOnlyName(props.block.tokens);
    return name ? props.pageEmbeds?.[name]?.blocks : undefined;
  };

  // Both renders ask this: the shared components only
  // `stopPropagation` a tap when the handler is set, so
  // withholding it while selecting is what turns a tap
  // into "extend the range" instead of "follow this ref".
  const tap = <A extends unknown[]>(h?: (...a: A) => void) =>
    props.selectionMode ? undefined : h;
  // The viewport is locked against pinch (`index.html`), so a tap on a
  // block image is how its detail is reached: full screen, with pinch
  // inside the viewer. Withheld while selecting, like every tap above.
  // The viewer is the app's (`lib/image-viewer.tsx`), not this row's: a
  // background reload remounts the row, and must not close it mid-pinch.
  const fenceView = (fence: NonNullable<ReturnType<typeof detectFence>>) => {
    const plainFence = () => (
      <HighlightedCode
        language={fence.language}
        code={fence.body || " "}
      />
    );
    // A plugin content-transformer may claim this fence's
    // language: render its descriptor inline (text/markdown
    // or a sandboxed iframe for `rich`), falling back to the
    // plain highlighted code while it loads or if it declines.
    const transformer = transformerFor(fence.language);
    const choice = chooseFence({
      hasTransformer: transformer != null,
      language: fence.language,
      diagrams: diagramsMode(),
    });
    if (choice === "plugin" && transformer) {
      return (
        <PluginFence
          blockId={props.block.id}
          transformer={transformer}
          body={fence.body}
          fallback={plainFence}
        />
      );
    }
    if (choice === "diagram") {
      return (
        <DiagramFence
          source={fence.body}
          onOpenPage={tap(props.onRefClick)}
          onLinkClick={tap(props.onLinkClick)}
          fallback={plainFence()}
        />
      );
    }
    return plainFence();
  };
  // The attribute line sits under every shape, a fence and a table
  // included: those branches used to return before reaching it, so a
  // block whose text was one of them hid its properties (issue #742).
  // The properties are the block's, not the prose's.
  //
  // It owns its own type scale — see the component. A `text-*` here
  // would put a second owner on it (`property-line.test.ts`).
  const propertiesLine = () => (
    <BlockProperties
      properties={props.block.properties}
      tokens={props.block.property_tokens}
      onRefClick={tap(props.onRefClick)}
      label="Block properties"
      onOpen={
        props.onOpenProperties
          ? () => props.onOpenProperties?.(props.block.id)
          : undefined
      }
    />
  );
  const fence = detectFence(props.block.text);
  if (fence) {
    return (
      <>
        {fenceView(fence)}
        {propertiesLine()}
      </>
    );
  }
  // No `onEdit` on purpose: the tap bubbles to this
  // row's handler (focus, or extend the range), exactly
  // like a tap on prose.
  if (props.block.table) {
    return (
      <>
        <MarkdownTable
          table={props.block.table}
          onRefClick={tap(props.onRefClick)}
          onBlockRefClick={tap(props.onBlockRefClick)}
          onTagClick={tap(props.onTagClick)}
          onLinkClick={tap(props.onLinkClick)}
        />
        {propertiesLine()}
      </>
    );
  }
  // The quote chrome lives on the wrapper one level up, and a heading
  // is drawn by the `<p>` below: strip both markers, quote first, so
  // neither one double-paints. Accessors, so an edit to a mounted
  // block is picked up.
  const quote = () => splitQuote(props.block.text);
  const heading = () => splitHeading(quote().body);
  const tokens = () => {
    const unquoted = quote().quoted
      ? stripQuoteFromTokens(props.block.tokens)
      : props.block.tokens;
    return heading().level ? stripHeadingFromTokens(unquoted) : unquoted;
  };
  const textClass = () => {
    const level = heading().level;
    if (!level) return "text-body leading-(--outl-block-leading)";
    // DONE brings its own, dimmer colour: two colour utilities on one
    // element would be settled by stylesheet order.
    const dim =
      level === 6 && props.block.todo !== "DONE"
        ? " text-(--color-outl-fg-dim)"
        : "";
    return `${HEADING_CLASS[level]}${dim}`;
  };
  // `whitespace-pre-wrap`, as the desktop's prose has: a block's text
  // can hold several lines, and without it they ran together into one.
  return (
    <>
    <p
      class={`whitespace-pre-wrap break-words ${textClass()}${
        props.block.todo === "DONE"
          ? " text-(--color-outl-fg-dimmer) line-through"
          : ""
      }`}
      role={heading().level ? "heading" : undefined}
      aria-level={heading().level ?? undefined}
    >
      <Show
        when={heading().body.length > 0}
        fallback={
          <span class="italic text-(--color-outl-fg-dimmer)">
            Empty block
          </span>
        }
      >
        <MarkdownInline
          tokens={tokens()}
          variant="inline"
          blockAssets
          embeds={props.embeds}
          pageEmbeds={props.pageEmbeds}
          onRefClick={tap(props.onRefClick)}
          onBlockRefClick={tap(props.onBlockRefClick)}
          onTagClick={tap(props.onTagClick)}
          onLinkClick={tap(props.onLinkClick)}
          onImageOpen={props.selectionMode ? undefined : openImageViewer}
        />
      </Show>
    </p>
    {/* `remind::` was invisible in the outline, which is
        why this row exists at all. It is a sibling of
        the `<p>` and not a child: the line is a `<div>`,
        and a `<div>` inside a `<p>` is invalid markup
        that only survives because nothing re-parses it.

        It owns its own type scale — see the component.
        A `text-*` here would put a second owner on it
        (`property-line.test.ts`). */}
    {propertiesLine()}
    {/* A block that is *only* `![[page]]` expands that
        page's top-level blocks beneath its title, through
        the same read-only `<EmbeddedSubtree />` the
        desktop uses. Nothing is drawn until the resolve
        answers with rows: the title line is already on
        screen as the embed's own placeholder, so the
        page never enters a load state for it
        (`UX.md` → Never block a keystroke). */}
    <Show when={pageEmbedBlocks()?.length}>
      <EmbeddedSubtree
        nodes={pageEmbedBlocks()!}
        embeds={props.embeds}
        pageEmbeds={props.pageEmbeds}
      />
    </Show>
    </>
  );
}
