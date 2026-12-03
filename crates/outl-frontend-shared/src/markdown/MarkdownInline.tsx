import { createResource, For, JSX, Match, Show, Switch } from "solid-js";

import { readAssetDataUrl } from "../api/commands";
import { ImageIcon, PageIcon } from "../icons";
import type { InlineToken, ResolvedBlock } from "../api/types";
import { PageEmbedTitle, type PageEmbedMap } from "./PageEmbed";
import {
  assetFileName,
  isAssetLink,
  isImagePath,
  isSafeHttpUrl,
} from "../links";
import { imageOpenAttrs, type ImageOpenHandler } from "./image-open";

/** Resolved block content keyed by ref handle (`blk-XXXXXX`). Both
 *  `((…))` inline refs and `!((…))` embeds resolve through the same
 *  map — see {@link ResolvedBlock}. */
export type EmbedMap = Record<string, ResolvedBlock>;

/** Task glyph prefix for a resolved block's `status`
 *  (`"todo"`/`"doing"`/`"done"`), shared by the `blockref` and `embed`
 *  renders. Same glyphs the TUI draws. */
function statusMark(status: ResolvedBlock["status"]): string {
  if (status === "done") return "✓ ";
  if (status === "doing") return "◐ ";
  if (status === "todo") return "☐ ";
  return "";
}

/**
 * Button affordances (role / tabindex / click + Enter/Space handlers) for
 * a `<span>` that behaves as a link when `onLinkClick` is wired. Returns
 * `{}` when it isn't — an inert link must stay a plain span, not a fake
 * button that makes a screen reader announce a dead control and traps a
 * keyboard tab stop. Shared by the `link` case and the asset `FileChip`.
 */
function clickableAttrs(
  href: string,
  onLinkClick?: (href: string) => void,
): JSX.HTMLAttributes<HTMLSpanElement> {
  if (!onLinkClick) return {};
  const fire = () => onLinkClick(href);
  return {
    role: "button",
    tabindex: 0,
    onClick: (e: MouseEvent) => {
      e.stopPropagation();
      fire();
    },
    onKeyDown: (e: KeyboardEvent) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        e.stopPropagation();
        fire();
      }
    },
  };
}

/**
 * A clickable chip standing in for an asset that isn't rendered inline
 * (a PDF, an unknown file type, or an image whose bytes failed to load).
 *
 * Clicking / Enter / Space fires `onLinkClick(href)` — the client routes
 * an `assets/…` href to `openAsset` (OS default viewer), the same path
 * the `link` case uses. When no handler is wired the chip is inert text,
 * not a fake button (screen-reader / keyboard parity with the link case).
 */
function FileChip(props: {
  href: string;
  label: string;
  /** Leading glyph. A line icon from `../icons`, never an emoji: it has
   *  to take the chip's colour and render the same on every OS. */
  icon?: JSX.Element;
  onLinkClick?: (href: string) => void;
}): JSX.Element {
  const a11y = clickableAttrs(props.href, props.onLinkClick);
  return (
    <span
      {...a11y}
      class="inline-flex items-center gap-1 rounded-md bg-(--color-outl-border)/30 px-1.5 py-0.5 text-[length:calc(14px*var(--outl-type-scale,1))] text-(--color-outl-fg)"
      classList={{ "cursor-pointer": !!props.onLinkClick }}
    >
      {props.icon ?? <PageIcon />}
      {props.label}
    </span>
  );
}

/**
 * Render a block's pre-tokenized inline markdown.
 *
 * The Rust backend (`outl_md::tokenize_owned`) tokenizes every block
 * before it leaves the workspace, so the renderer receives the
 * tokens directly. No parallel TS tokenizer lives here — adding a
 * new variant in `outl_md::InlineTok` plus its `InlineToken`
 * counterpart and a render case below is the whole flow.
 *
 * Variants currently supported:
 *
 * - `**bold**`, `*italic*` / `_italic_`, `~~strike~~`, `` `code` ``
 * - `[label](url)` links — clickable when the host passes
 *   `onLinkClick` (desktop wires it to the Tauri opener so the URL
 *   opens in the system browser); inert text otherwise. A URL typed as
 *   plain text (`https://x.com`, `<https://x.com>`) arrives as the same
 *   `link` token with `value === href`, so it renders and opens the same
 *   way. Detection is Rust's (`outl_md::tokenize`), pinned with
 *   `bare-url.test.tsx` by `outl-md/tests/bare-url-cases.json`.
 * - `[[page name]]` wiki refs and `#tag` (visual style controlled
 *   by `variant`)
 * - `((blk-XXXXXX))` block refs and `!((blk-XXXXXX))` embeds
 * - `![[page]]` page embeds — the resolved page's title (through
 *   `pageEmbeds`), or the literal `![[name]]` when it did not resolve
 * - `![alt](href)` images / assets — an `<img>` for image extensions
 *   (local `assets/…` resolved to a `data:` URL via `readAssetDataUrl`,
 *   remote `http(s)` loaded directly), a clickable file chip for pdf /
 *   other kinds (opens via `onLinkClick` → the client's `openAsset`)
 *
 * ## `variant`
 *
 * - **`"inline"`** — coloured text with no chip background, underlined
 *   only under a hovering pointer, the way a native text view draws a
 *   link (DESIGN.md → "Native feel"). Tailwind's `hover:` only applies
 *   where the device can hover, so on a phone the colour alone carries
 *   it, which is the same rule, not a second one. No `title`: the link
 *   text is already the URL or its label.
 *   Both GUI clients use it for block text (desktop first, mobile since
 *   PR #362: one visual language, refs read as links, not buttons). Mobile
 *   keeps a 44pt touch target by widening each `.outl-ref`'s hit area in
 *   its own CSS, not by drawing a chip. Uses the
 *   canonical `--color-outl-ref-link-fg` (and `--color-outl-tag-link-fg`)
 *   tokens for separate hues on refs vs tags.
 * - **`"pill"`** (default) — chips with filled backgrounds, using
 *   `--color-outl-accent`. No client renders block text with it any
 *   more; it stays the default for compact read-only contexts.
 *
 * The host client supplies the matching CSS custom properties; the
 * renderer is otherwise unaware of the active theme.
 */
type Variant = "pill" | "inline";

interface MarkdownInlineProps {
  /** Tokens produced by `outl_md::tokenize_owned` on the backend. */
  tokens: InlineToken[];
  /** Render style. Defaults to `"pill"` (chips). Desktop and mobile
   *  both pass `"inline"` for block text: coloured links. */
  variant?: Variant;
  /** Whether the context permits assets (e.g. images) to render as block
   *  elements (`<img>`). Defaults to `false` when `variant === "inline"`
   *  (compact inline contexts like breadcrumbs, previews, backlinks, embedded subtrees)
   *  and `true` when `variant === "pill"`. Desktop's main `BlockRow` passes
   *  `blockAssets={true}` (with `variant="inline"`) so images render as `<img>`
   *  without altering the desktop text affordances on refs, tags, and links. */
  blockAssets?: boolean;
  /** Invoked when the user taps a `[[ref]]`. The argument is the
   * target name (slug or page title) inside the brackets. Skip the
   * default tap handling (e.g. when this lives inside a textarea). */
  onRefClick?: (target: string) => void;
  /** Invoked when the user taps a `#tag`. */
  onTagClick?: (tag: string) => void;
  /** Invoked when the user taps an external `[label](url)` link. The
   * argument is the raw `href`. When omitted the link renders as inert
   * text (mobile / backlink contexts that don't open URLs yet). */
  onLinkClick?: (href: string) => void;
  /** Resolved embed content keyed by handle. When present, `embed`
   *  tokens render the source block's text instead of a chip. */
  embeds?: EmbedMap;
  /** Resolved page content keyed by the name inside `![[…]]`. The twin
   *  of {@link embeds} for page embeds: when present, a `pageembed`
   *  token renders the target page's title, and when absent it renders
   *  the literal `![[name]]`. The *expansion* of the page's blocks is
   *  the client's call (`pageEmbedOnlyName` + `<EmbeddedSubtree />`);
   *  this renderer only ever draws the one line. */
  pageEmbeds?: PageEmbedMap;
  /** Invoked when the user taps a block `<img>` (mobile's full-screen
   *  viewer). Omitted, the image is inert and the tap is the row's. */
  onImageOpen?: ImageOpenHandler;
}

/**
 * Declared mirror of `outl_md::view::is_thematic_break`: three or more of
 * one of `-` `*` `_`, optionally spaced, nothing else. Rust owns the rule;
 * the pin is `MarkdownInline.test.tsx`.
 */
export function isThematicBreak(line: string): boolean {
  const t = line.replace(/[ \t]/g, "");
  return /^(-{3,}|\*{3,}|_{3,})$/.test(t);
}

/** A block whose whole text is one thematic break draws a rule. */
function ruleOnly(tokens: InlineToken[]): boolean {
  return (
    tokens.length === 1 &&
    tokens[0].kind === "plain" &&
    isThematicBreak(tokens[0].value)
  );
}

export function MarkdownInline(props: MarkdownInlineProps): JSX.Element {
  return (
    <Show when={!ruleOnly(props.tokens)} fallback={<hr class="my-2 border-t border-(--color-outl-border)" />}>
      <MarkdownTokens {...props} />
    </Show>
  );
}

function MarkdownTokens(props: MarkdownInlineProps): JSX.Element {
  const variant = (): Variant => props.variant ?? "pill";
  const allowBlockAssets = (): boolean =>
    props.blockAssets ?? (variant() !== "inline");

  return (
    <For each={props.tokens}>
      {(tok) => {
        switch (tok.kind) {
          case "plain":
            return <span>{tok.value}</span>;
          // Bold / italic / strike recurse: their `inner` is a
          // fully-tokenized list, so nested refs/tags/block-refs
          // re-enter the renderer and pick up their own styling
          // under the wrapping element. Without this recursion the
          // pattern `**[[avelino]]**` rendered as literal text.
          case "bold":
            return (
              <span class="font-semibold">
                <MarkdownInline
                  tokens={tok.inner}
                  variant={props.variant}
                  blockAssets={props.blockAssets}
                  onRefClick={props.onRefClick}
                  onTagClick={props.onTagClick}
                  onLinkClick={props.onLinkClick}
                  embeds={props.embeds}
                  pageEmbeds={props.pageEmbeds}
                  onImageOpen={props.onImageOpen}
                />
              </span>
            );
          case "italic":
            return (
              <span class="italic">
                <MarkdownInline
                  tokens={tok.inner}
                  variant={props.variant}
                  blockAssets={props.blockAssets}
                  onRefClick={props.onRefClick}
                  onTagClick={props.onTagClick}
                  onLinkClick={props.onLinkClick}
                  embeds={props.embeds}
                  pageEmbeds={props.pageEmbeds}
                  onImageOpen={props.onImageOpen}
                />
              </span>
            );
          case "strike":
            return (
              <span class="line-through opacity-70">
                <MarkdownInline
                  tokens={tok.inner}
                  variant={props.variant}
                  blockAssets={props.blockAssets}
                  onRefClick={props.onRefClick}
                  onTagClick={props.onTagClick}
                  onLinkClick={props.onLinkClick}
                  embeds={props.embeds}
                  pageEmbeds={props.pageEmbeds}
                  onImageOpen={props.onImageOpen}
                />
              </span>
            );
          case "highlight":
            return (
              <mark class="rounded-[0.2em] bg-(--color-outl-highlight-bg) px-[0.15em] text-(--color-outl-highlight-fg)">
                <MarkdownInline
                  tokens={tok.inner}
                  variant={props.variant}
                  blockAssets={props.blockAssets}
                  onRefClick={props.onRefClick}
                  onTagClick={props.onTagClick}
                  onLinkClick={props.onLinkClick}
                  embeds={props.embeds}
                  pageEmbeds={props.pageEmbeds}
                  onImageOpen={props.onImageOpen}
                />
              </mark>
            );
          case "code":
            return (
              <code class="rounded bg-(--color-outl-border)/30 px-1 py-0.5 font-mono text-[length:calc(14px*var(--outl-type-scale,1))]">
                {tok.value}
              </code>
            );
          case "link": {
            const a11y = clickableAttrs(tok.href, props.onLinkClick);
            return (
              <Show
                when={variant() === "inline"}
                fallback={
                  <span
                    {...a11y}
                    data-outl-link={tok.href}
                    class="text-(--color-outl-accent) underline active:opacity-60"
                    classList={{ "cursor-pointer": !!props.onLinkClick }}
                  >
                    {tok.value}
                  </span>
                }
              >
                <span
                  {...a11y}
                  data-outl-link={tok.href}
                  class="outl-ref text-(--color-outl-md-link-fg) decoration-(--color-outl-md-link-fg)/60 underline-offset-2 hover:underline"
                  classList={{ "cursor-pointer": !!props.onLinkClick }}
                >
                  {tok.value}
                </span>
              </Show>
            );
          }
          case "image": {
            const label = assetFileName(tok.href);
            // The compact inline variant (breadcrumbs, previews, backlinks) can't
            // hold a block image without breaking the line, so any asset
            // renders as an inline-sized chip there. When block assets are permitted
            // (the main outline row on mobile and desktop), the real <img> renders below.
            if (!allowBlockAssets()) {
              return (
                <FileChip
                  href={tok.href}
                  label={tok.alt || label}
                  icon={isImagePath(tok.href) ? <ImageIcon /> : <PageIcon />}
                  onLinkClick={props.onLinkClick}
                />
              );
            }
            // Non-image file (pdf, unknown) → clickable chip that opens
            // in the OS viewer (via the client's onLinkClick asset
            // routing). No inline embed for the MVP.
            // TODO(#203): inline PDF viewer
            if (!isImagePath(tok.href)) {
              return (
                <FileChip
                  href={tok.href}
                  label={tok.alt || label}
                  onLinkClick={props.onLinkClick}
                />
              );
            }
            const imgClass =
              "my-1 block h-auto max-h-96 max-w-full rounded-lg";
            // A remote image loads straight from its URL, but only over
            // http(s): the href comes from synced / imported markdown, so
            // an arbitrary scheme (file:, data:, javascript:) is refused
            // and shown as a chip instead of being hit as an <img src>. A
            // local `assets/…` asset has no web origin the webview can
            // reach, so its bytes come back from the backend as a `data:`
            // URL.
            if (!isAssetLink(tok.href)) {
              if (!isSafeHttpUrl(tok.href)) {
                return (
                  <FileChip
                    href={tok.href}
                    label={tok.alt || label}
                    icon={<ImageIcon />}
                    onLinkClick={props.onLinkClick}
                  />
                );
              }
              return (
                <img
                  draggable={false}
                  src={tok.href}
                  alt={tok.alt}
                  loading="lazy"
                  class={imgClass}
                  {...imageOpenAttrs(tok.href, tok.alt, props.onImageOpen)}
                />
              );
            }
            const [dataUrl] = createResource(
              () => tok.href,
              readAssetDataUrl,
            );
            return (
              <Switch
                fallback={
                  <FileChip
                    href={tok.href}
                    label={tok.alt || label}
                    icon={<ImageIcon />}
                    onLinkClick={props.onLinkClick}
                  />
                }
              >
                <Match when={dataUrl.loading}>
                  <span
                    class="inline-flex items-center gap-1 rounded-md bg-(--color-outl-border)/30 px-1.5 py-0.5 text-[length:calc(14px*var(--outl-type-scale,1))] text-(--color-outl-fg-dim)"
                    aria-label={tok.alt || label}
                  >
                    <ImageIcon />
                    {tok.alt || label}…
                  </span>
                </Match>
                <Match when={!dataUrl.error && dataUrl()}>
                  {(src) => (
                    <img
                      draggable={false}
                      src={src()}
                      alt={tok.alt}
                      loading="lazy"
                      class={imgClass}
                      {...imageOpenAttrs(src(), tok.alt, props.onImageOpen)}
                    />
                  )}
                </Match>
              </Switch>
            );
          }
          case "ref":
            return (
              <Show
                when={variant() === "inline"}
                fallback={
                  <span
                    role="button"
                    data-outl-ref={tok.value}
                    onClick={(e) => {
                      if (!props.onRefClick) return;
                      e.stopPropagation();
                      props.onRefClick(tok.value);
                    }}
                    class="rounded-md bg-(--color-outl-accent)/12 px-1.5 py-0.5 text-[length:calc(15px*var(--outl-type-scale,1))] font-medium text-(--color-outl-accent) active:opacity-60"
                  >
                    {tok.value}
                  </span>
                }
              >
                <span
                  role="button"
                  data-outl-ref={tok.value}
                  onClick={(e) => {
                    if (!props.onRefClick) return;
                    e.stopPropagation();
                    props.onRefClick(tok.value);
                  }}
                  class="outl-ref cursor-pointer text-(--color-outl-ref-link-fg) decoration-(--color-outl-ref-link-fg)/60 underline-offset-2 hover:underline"
                >
                  {tok.value}
                </span>
              </Show>
            );
          case "tag":
            return (
              <Show
                when={variant() === "inline"}
                fallback={
                  <span
                    role="button"
                    data-outl-tag={tok.value}
                    onClick={(e) => {
                      if (!props.onTagClick) return;
                      e.stopPropagation();
                      props.onTagClick(tok.value);
                    }}
                    class="text-(--color-outl-accent) active:opacity-60"
                  >
                    {tok.value}
                  </span>
                }
              >
                <span
                  role="button"
                  data-outl-tag={tok.value}
                  onClick={(e) => {
                    if (!props.onTagClick) return;
                    e.stopPropagation();
                    props.onTagClick(tok.value);
                  }}
                  class="outl-ref cursor-pointer text-(--color-outl-tag-link-fg) decoration-(--color-outl-tag-link-fg)/60 underline-offset-2 hover:underline"
                >
                  {/* The Rust token serialiser stores the leading `#` in
                      `value` already (see `outl_md::inline::InlineToken::from_borrowed`
                      and the `round_trips_every_variant_into_serializable_form`
                      contract test that asserts `tag == "#tag"`). Adding
                      another `#` here paints it twice (`##avelino`) —
                      bug seen on desktop pretty render. */}
                  {tok.value}
                </span>
              </Show>
            );
          case "blockref": {
            // `((blk-XXXXXX))` inline ref. When the handle resolves
            // (host passed `embeds`), render the source block's text
            // Roam-style — an inline reference, not the raw handle.
            // Orphan handles (unresolved) keep the neutral chip so a
            // dangling ref is still visible. Display-only: the issue
            // (#147) is the render layer; no onClick is added here.
            // Read inside `<Show when>`, never as a `const` here: this
            // callback runs once per token, and the resolve lands a
            // round-trip after the row is mounted. A const captured the
            // map as it was at mount and the handle stayed raw.
            return (
              <Show
                when={props.embeds?.[tok.value]}
                fallback={
                  <span class="rounded bg-(--color-outl-border)/30 px-1 font-mono text-[length:calc(13px*var(--outl-type-scale,1))] text-(--color-outl-fg-dim)">
                    {tok.value}
                  </span>
                }
              >
                {(resolved) => {
                  const mark = () => statusMark(resolved().status);
                  return (
                    <Show
                      when={variant() === "inline"}
                      fallback={
                        <span class="rounded-md bg-(--color-outl-accent)/12 px-1.5 py-0.5 text-[length:calc(15px*var(--outl-type-scale,1))] font-medium text-(--color-outl-accent)">
                          {mark()}
                          {resolved().text}
                        </span>
                      }
                    >
                      <span class="text-(--color-outl-ref-link-fg)">
                        {mark()}
                        {resolved().text}
                      </span>
                    </Show>
                  );
                }}
              </Show>
            );
          }
          case "embed": {
            return (
              <Show
                when={props.embeds?.[tok.value]}
                fallback={
                  <span class="rounded bg-(--color-outl-accent)/12 px-1 font-mono text-[length:calc(13px*var(--outl-type-scale,1))] text-(--color-outl-accent)">
                    !{tok.value}
                  </span>
                }
              >
                {(resolved) => (
                  <span class="rounded bg-(--color-outl-accent)/8 px-1 py-0.5 text-[length:calc(13px*var(--outl-type-scale,1))] text-(--color-outl-fg)">
                    ↳ {statusMark(resolved().status)}
                    {resolved().text}
                  </span>
                )}
              </Show>
            );
          }
          case "pageembed":
            // `![[page]]` — the page-level embed. One line here (the
            // target's title, or the literal when it did not resolve);
            // the page's blocks are expanded by the client, under a
            // block whose whole text is this token.
            //
            // `onRefClick` and not a handler of its own: a page embed
            // *is* a page reference, so following it means the same
            // thing as following `[[page]]`, and a second prop would be
            // a second answer to one question.
            return (
              <PageEmbedTitle
                name={tok.value}
                content={props.pageEmbeds?.[tok.value]}
                onOpenPage={props.onRefClick}
              />
            );
          case "emoji":
            // The backend's catalog gate guarantees `glyph` is set on
            // every Emoji token. Defensive fall-back: if a peer ever
            // ships an unknown shortcode (binary too old to know it),
            // render the literal `:shortcode:` form so the user sees
            // *something* instead of a blank span.
            return (
              <span
                title={`:${tok.shortcode}:`}
                aria-label={tok.shortcode}
                class="mx-0.5"
              >
                {tok.glyph || `:${tok.shortcode}:`}
              </span>
            );
        }
      }}
    </For>
  );
}
