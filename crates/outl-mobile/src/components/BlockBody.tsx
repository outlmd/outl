import { Show, onCleanup } from "solid-js";
import type { BlockNode } from "@outl/shared/api/types";
import type { BlockRefClickHandler, EmbedMap, PageEmbedMap } from "@outl/shared/markdown";
import { QuoteWrap, isBlockQuoted } from "@outl/shared/markdown";
import type { CaretExit } from "@outl/shared/caret-nav";
import { createLongPress } from "../lib/long-press";
import { BulletOrCheckbox, CollapseTriangle } from "./BlockMarkers";
import { BlockReadBody } from "./BlockReadBody";
import { EditableTextarea } from "./BlockTextarea";

/** Horizontal step per outline level. */
export const INDENT_PX = 22;

/**
 * Left padding of a row at `depth`. `BlockRow` positions its
 * parent→children guide line against the same number, which is why
 * this is a function and not two copies of `16 + depth * INDENT_PX`
 * in two files.
 */
export function rowPadLeft(depth: number): number {
  return 16 + depth * INDENT_PX;
}

/** Taps that land inside one of these were handled by that child (ref, tag, link, inline code, the bullet/checkbox, the textarea), so a row leaves them alone. Shared by the live row and the stream preview so the two cannot disagree. */
export const INTERACTIVE_TAP_TARGETS = "a,button,[role='button'],code,textarea,input,[data-property-edit]";

/**
 * One row's own content: the gesture layer plus the read / edit
 * branch. The recursion, the swipe affordance and the haptics live in
 * `BlockRow`; what is here is "what does this row show, and what does
 * a touch on it mean".
 *
 * The gesture rules are the load-bearing part. Three of them answer
 * the same question — *who already handled this touch?* — and they do
 * not collapse into one: a press that starts on a ref must not arm the
 * long-press timer (`pressedInteractive`), a click that a child
 * already consumed must not fall through to "start editing"
 * (`onClick`), and while a range selection is active every touch on
 * the row means "extend the range to here" regardless of what it
 * landed on.
 */
export function BlockBody(props: {
  block: BlockNode;
  editing: boolean;
  /** Lazy accessor — only read inside the edit-mode branch so non-
   *  editing rows don't subscribe to `draft()`. */
  draftText: () => string;
  depth: number;
  /** `true` when the block has at least one child. Drives the
   *  triangle marker (▶/▼). */
  hasChildren: boolean;
  /** Flip `block.collapsed`. No-op visually when `hasChildren` is
   *  `false`; the tap target hides itself in that case. */
  onToggleCollapse: () => void;
  onStartEdit: () => void;
  onDraftChange: (text: string) => void;
  onCommitEdit: () => void;
  /** Backspace pressed while the textarea is already empty
   *  (`DeleteEmptyBlock`, RFC 0254 phase 4b) — the caller decides
   *  whether that's an immediate delete or a confirm prompt. */
  onDeleteEmpty?: () => void;
  /** An arrow key walked the caret off this block's edge — see
   *  `BlockTextarea`. Returns whether the step was taken. */
  onCaretExit?: (exit: CaretExit) => boolean;
  onToggleTodo: () => void;
  /** Zoom in on this block. When set, a tap on the plain bullet dot
   *  focuses instead of marking TODO. `undefined` keeps the dot's
   *  mark-as-TODO tap. */
  onFocusBlock?: () => void;
  onLongPress: () => void;
  onRefClick?: (target: string) => void;
  onBlockRefClick?: BlockRefClickHandler;
  onTagClick?: (tag: string) => void;
  /** External `[label](url)` link tap — opens in the system browser. */
  onLinkClick?: (href: string) => void;
  /** Open the properties sheet on this block. The attribute line
   *  under the text is the tap target; editing a field is the
   *  sheet's job, never the outline's. */
  onOpenProperties?: (blockId: string) => void;
  /** Resolved `((blk-…))` / `!((blk-…))` sources, keyed by handle. */
  embeds?: EmbedMap;
  /** Resolved `![[page]]` targets, keyed by the name as written. */
  pageEmbeds?: PageEmbedMap;
  onTextareaMount?: (el: HTMLTextAreaElement) => void;
  /** See `BlockRowProps.onPasteMarkdown`. The parent has already
   *  injected `blockId`; this variant gets the caret + text. */
  onPasteMarkdown?: (caret: number, text: string) => void;
  /** RFC 0254 phase 3 — see `BlockRowProps.selectionMode`. */
  selectionMode?: boolean;
  /** Is *this* block inside the active range? The parent already
   *  resolved membership via `selectionSet.has(id)`; `BlockBody`
   *  never sees the set itself. */
  selected?: boolean;
  /** Fired for every tap on this row while `selectionMode` is true,
   *  in place of `onStartEdit` / the bullet / the checkbox / the
   *  collapse triangle — a tap anywhere on a row means "extend the
   *  range to here" while selecting, full stop. */
  onSelectTap?: () => void;
  /** How many blocks cite this one with `((blk-...))` / `!((blk-...))`.
   *  Zero or absent draws nothing. */
  refCount?: number;
  /** Open the sheet listing those blocks. Withheld while a range is
   *  being selected, where every tap on the row extends the range. */
  onOpenRefs?: () => void;
}) {
  /**
   * True when the gesture started inside an interactive child — a
   * page ref (`[[…]]`), tag (`#…`), inline code, link, or any
   * `button`/`[role=button]`. Those need to handle their own taps;
   * we bail before arming the long-press timer or starting an edit
   * so the user actually navigates to the ref instead of opening
   * the textarea on top of it.
   */
  function pressedInteractive(e: PointerEvent): boolean {
    const target = e.target as HTMLElement | null;
    // The bullet is a `<button>`, so the selector below used to bail on
    // it and a hold that started there armed nothing — the menu was
    // reachable only from the row's text. Exempting that one control is
    // narrower than loosening the selector: a ref, a tag, a link,
    // inline code, the fold triangle and the textarea all still handle
    // their own touch, and a hold on any of them still opens nothing.
    if (target?.closest("[data-block-bullet]")) return false;
    return !!target?.closest(INTERACTIVE_TAP_TARGETS);
  }

  // Hold timing, drift tolerance, the buzz, the click a hold leaves
  // behind and the system callout are all the recogniser's
  // (`lib/long-press.ts`), shared with the page title and the page
  // rows, so no two of them feel different.
  // `disabled` suppresses the whole gesture while a range selection
  // is active: opening the context menu mid-batch-op would let the
  // user fire a single-block action (delete, indent, …) that only
  // touches the long-pressed row while the toolbar implies it acts
  // on the whole range — a correctness trap, not just a UX wrinkle.
  // A row in edit is `disabled` too, which keeps it out of the targets
  // iOS's own hold hit-tests, so its textarea keeps selection and Paste.
  // `ignore` leaves a press to a child that handles its own touch.
  //
  // The bullet and the checkbox `stopPropagation` their taps, so the
  // row's `onClick` never sees theirs. That is why the click a hold
  // produces is eaten in the capture phase (`bind()`): it is gone
  // before the bullet can zoom or mark TODO on the way out.
  const longPress = createLongPress({
    onLongPress: () => props.onLongPress(),
    menu: "block",
    disabled: () => (props.selectionMode ?? false) || props.editing,
    ignore: (e) => pressedInteractive(e),
  });

  function onClick(e: MouseEvent) {
    // While a selection is active, every tap on the row body (or any
    // interactive span whose own handler we've turned off — see the
    // `selectionMode ? undefined : …` wiring in `BlockReadBody`)
    // means "extend the range to here", not "start editing" or
    // "follow this ref". The bullet / checkbox / collapse triangle
    // have their own `onSelectTap` override at their call sites below,
    // since those buttons `stopPropagation` unconditionally and would
    // never let this handler see the click at all.
    if (props.selectionMode) {
      props.onSelectTap?.();
      return;
    }
    // A tap that landed inside an interactive child has already been
    // handled by that child (`stopPropagation` on the ref/tag span,
    // the checkbox button, etc). Don't fall through into "start
    // edit" — that's how tap-on-ref kept opening the editor.
    if ((e.target as HTMLElement | null)?.closest(INTERACTIVE_TAP_TARGETS)) {
      return;
    }
    if (!props.editing) props.onStartEdit();
  }

  // A row can unmount mid-hold (a sync reload repaints the outline);
  // the timer would fire onto a component that no longer exists.
  onCleanup(() => longPress.cancel());

  const padLeft = () => rowPadLeft(props.depth);

  return (
    <div
      // `data-block-id` lets the drag-and-drop drop handler resolve which
      // block a dropped file landed on (`document.elementFromPoint` →
      // `.closest("[data-block-id]")`). This div wraps only the block's own
      // row (bullet + body); children render in a sibling container, so a
      // point over a child resolves to the nearest child's id, not this one.
      data-block-id={props.block.id}
      class="group flex items-start gap-2.5 rounded-md py-[5px] pr-4 transition-colors"
      classList={{
        // Unmistakable, matches the desktop's 18%-opacity Visual
        // highlight (same accent, same idea) so a user who moves
        // between clients recognises the state on sight.
        "bg-(--color-outl-accent)/[0.16]":
          (props.selectionMode ?? false) && (props.selected ?? false),
      }}
      style={{ "padding-left": `${padLeft()}px` }}
      {...longPress.bind()}
      onClick={onClick}
    >
      <CollapseTriangle
        visible={props.hasChildren}
        collapsed={props.block.collapsed}
        onToggle={() => {
          // While selecting, every tap on this row — including the
          // fold triangle — extends the range instead of folding.
          // These two buttons `stopPropagation` unconditionally, so
          // the override has to live here rather than in the shared
          // `onClick` above, which would never see the event.
          if (props.selectionMode) {
            props.onSelectTap?.();
            return;
          }
          props.onToggleCollapse();
        }}
      />

      {(() => {
        // Keep the list marker outside the quote chrome so a quote is
        // visually the body of a normal outline block. The
        // CollapseTriangle also stays outside the chrome.
        const bullet = (
          <BulletOrCheckbox
            todo={props.editing ? null : props.block.todo}
            onToggle={() => {
              if (props.selectionMode) {
                props.onSelectTap?.();
                return;
              }
              props.onToggleTodo();
            }}
            // In selection mode the bullet always extends the range —
            // routed through `onFocus` so `<BulletOrCheckbox>` takes
            // that branch regardless of whether zoom (`onFocusBlock`)
            // is wired for this row. Whether this prop is `undefined` is
            // what decides the dot's aria-label and which branch it
            // takes, so an always-set wrapper would silently turn
            // "Mark as TODO" into "Zoom into block".
            onFocus={
              props.selectionMode
                ? () => props.onSelectTap?.()
                : props.onFocusBlock
                  ? () => props.onFocusBlock?.()
                  : undefined
            }
          />
        );
        const bodyDiv = (
          <div class="min-w-0 flex-1">
            <Show
              when={props.editing}
              // The read branch is its own component because a backlink
              // row renders it too: one renderer, so a block reads the
              // same in "Linked from" as on its own page.
              fallback={
                <BlockReadBody
                  block={props.block}
                  selectionMode={props.selectionMode}
                  onRefClick={props.onRefClick}
                  onBlockRefClick={props.onBlockRefClick}
                  onTagClick={props.onTagClick}
                  onLinkClick={props.onLinkClick}
                  onOpenProperties={props.onOpenProperties}
                  embeds={props.embeds}
                  pageEmbeds={props.pageEmbeds}
                />
              }
            >
              <EditableTextarea
                value={props.draftText()}
                onInput={props.onDraftChange}
                onBlur={props.onCommitEdit}
                onMount={props.onTextareaMount}
                onPaste={props.onPasteMarkdown}
                onDeleteEmpty={props.onDeleteEmpty}
                onCaretExit={props.onCaretExit}
              />
            </Show>
          </div>
        );
        // Tailwind classes are passed as **string literals** so the
        // JIT discovers them at build time — the shared `<QuoteWrap />`
        // just composes the conditional `class=` attribute.
        return (
          <>
            {bullet}
            <QuoteWrap
              quoted={isBlockQuoted(props.block.text)}
              baseClass="flex min-w-0 flex-1"
              chromeClass="rounded-r-md border-l-2 border-(--color-outl-fg-dim)/40 bg-(--color-outl-fg-dim)/[0.05] pl-2"
            >
              {bodyDiv}
            </QuoteWrap>
            <Show when={(props.refCount ?? 0) > 0 && !props.editing}>
              {/* The glyph stays small; the 44pt box borrows the row's own
                  padding (`-my-2`) so a count never makes a row taller. */}
              <button
                type="button"
                data-block-ref-count={props.refCount}
                aria-label={`${props.refCount} blocks cite this block`}
                class="-my-2 flex min-h-11 min-w-8 shrink-0 items-center justify-center text-micro tabular-nums text-(--color-outl-fg-dim) active:opacity-60"
                onClick={(e) => {
                  // In a range selection the row owns the tap.
                  if (props.selectionMode) return;
                  e.stopPropagation();
                  props.onOpenRefs?.();
                }}
              >
                {props.refCount}
              </button>
            </Show>
          </>
        );
      })()}
    </div>
  );
}
