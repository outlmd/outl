import { For, Show } from "solid-js";

import type { PageMeta, PageView } from "@outl/shared/api/types";
import type { FocusView } from "@outl/shared/outline";
import { GraphIcon, HistoryIcon, PageGlyph, PaperclipIcon } from "@outl/shared/icons";

import { pageHeaderKeydown } from "../lib/keyboard-reach";
import { appState, setAppState, toggleGraph } from "../lib/store";
import { dragRegion } from "../lib/window-chrome";
import { PageTitleEditor } from "./PageTitleEditor";
import { PagePropertyBand } from "./PagePropertyBand";
import { ZoomTitle } from "./ZoomTitle";

/**
 * Everything above the outline: the eyebrow, the title, the two icon
 * buttons beside the slug, and the page's own `key:: value` property band.
 *
 * Lifted out of `<OutlineView />` verbatim when the title became the
 * rename door — that file is frozen by the size ratchet
 * (`.github/file-size-baseline.txt`), and new behaviour belongs in a
 * sibling rather than in the file that was already too big.
 *
 * It owns no mutations. Everything that writes is a prop, so the page's
 * single writer stays `applyPageState` through `<OutlineView />`'s
 * `applyView` (`lib/page-view.ts`).
 */
export function PageHeader(props: {
  /** The zoom, resolved: the focused block's subtree + breadcrumb. */
  focus: () => FocusView | null;
  pageCrumbLabel: () => string;
  onAttachFile: () => void;
  onRefClick: (target: string) => void;
  onTagClick: (tag: string) => void;
  onLinkClick: (href: string) => void;
  onSetPageProperty: (key: string, value: string) => void;
  onRenamed: (view: PageView) => void;
  /**
   * Journal stream: the day this header names. Omitted for the pinned
   * header, which always names `appState.page`.
   */
  page?: PageMeta;
  /** An unfocused stream day: same typography, none of the actions. */
  readOnly?: boolean;
  /**
   * `pinned` sits above the scroller (its own `px-12`); `first` / `next`
   * are inline in the stream, where the scroller already pads the sides.
   * `next` is a day below another one, so it carries less top room.
   */
  placement?: "pinned" | "first" | "next";
}) {
  const page = () => props.page ?? appState.page;
  const placement = () => props.placement ?? "pinned";
  // In the stream the header has no box of its own (`contents`): its
  // eyebrow + title are the day's pinned unit and must be a direct child of
  // the day's section for sticky to be bounded by it (`StreamDay`). The
  // property band stays out of the unit so a pinned heading is two lines,
  // never a form.
  const inStream = () => placement() !== "pinned";
  // The controls below — the title's rename door, Attach file, Page
  // history — are one roving group. They are chrome, not catalog
  // actions, so arrows are their reach and no chord is minted
  // (`lib/keyboard-reach.ts`).
  //
  // No rule under the header: a full-width border read as two stacked
  // panes, not as a title naming the outline below it. `pt-16` clears
  // the chrome capsule, like the sidebar does.
  //
  // On macOS the title bar is an overlay, so the header's own padding and
  // the eyebrow's empty space are where the window drags from
  // (`lib/window-chrome.ts`). Bare attribute: the title, the slug and the
  // buttons are their own targets and stay clickable.
  return (
    <header
      class={inStream() ? "contents" : "px-12 pt-16 pb-3"}
      data-tauri-drag-region={dragRegion()}
      onKeyDown={pageHeaderKeydown}
    >
      <div class={inStream() ? "contents" : "mx-auto max-w-3xl"}>
        {/*
         * When zoomed (Roam/Workflowy focus) the header becomes the
         * focused block's own page-like header: a clickable path back
         * to the journal/page + ancestors as the eyebrow, and the
         * block's text as the title. Otherwise the normal page header.
         */}
        <Show
          when={props.focus()}
          fallback={
            <div
              class={inStream() ? "outl-stream-pin pt-11 pb-2" : undefined}
              data-stream-pin={inStream() ? "" : undefined}
              data-tauri-drag-region={inStream() ? dragRegion() : undefined}
            >
              {/*
               * Breadcrumb — mirrors the TUI's
               * `📅 Journal · Thursday, 2026-06-04` header. For pages,
               * it carries the slug instead.
               *
               * The eyebrow slot always reserves its row height
               * (`min-h-5`), even before the page loads (both inner
               * `<Show>`s off). Without the reserved height the row
               * collapses to 0 while `appState.page` is null at boot,
               * then pops in once the journal arrives and shoves the
               * `<h1>` title down — a visible layout shift. A stable
               * slot keeps the title pinned from the first frame.
               */}
              <div
                class="mb-2 flex min-h-5 items-baseline gap-1.5 text-chrome-secondary text-(--color-outl-fg-dim)"
                data-tauri-drag-region={dragRegion()}
              >
                <Show when={page()}>
                  <PageGlyph
                    icon={page()?.icon}
                    kind={page()?.kind}
                    class="self-center"
                  />
                  <Show when={page()?.kind === "journal"}>
                    <span>Journal ·</span>
                  </Show>
                  <span class="font-mono">{page()?.slug}</span>
                </Show>
                {/* Page chrome that is not the title: attach a file,
                 *  and page history (issue #241). A labelled `Attach
                 *  file` button over the first block put UI between
                 *  the title and the page's own text. */}
                <Show when={page() && !props.readOnly}>
                  <span class="ml-auto flex items-center gap-2.5">
                    <button
                      type="button"
                      data-outl-header-stop
                      class="opacity-50 hover:opacity-100"
                      title="Attach a file (PDF, image) as a new block"
                      aria-label="Attach a file"
                      onClick={props.onAttachFile}
                    >
                      <PaperclipIcon />
                    </button>
                    <button
                      type="button"
                      data-outl-header-stop
                      class="opacity-50 hover:opacity-100"
                      title="Page history"
                      aria-label="Page history"
                      onClick={() => setAppState("timelineOpen", true)}
                    >
                      <HistoryIcon />
                    </button>
                    <button
                      type="button"
                      data-outl-header-stop
                      class="opacity-50 hover:opacity-100"
                      title="Local graph — the pages this one links with"
                      aria-label="Local graph"
                      onClick={() => {
                        const slug = page()?.slug;
                        if (slug) toggleGraph({ focus: slug });
                      }}
                    >
                      <GraphIcon />
                    </button>
                  </span>
                </Show>
              </div>

              <h1 class="text-[24px] font-semibold leading-[1.2] tracking-[-0.011em]">
                <Show
                  when={page()}
                  fallback={<span class="opacity-40">No page open</span>}
                >
                  {/* The title is the rename door. `applyView` is the
                   *  same single writer (`applyPageState`) every other
                   *  reply in this component goes through; a merge
                   *  lands on another page and
                   *  `installPageChangeEffect` does the navigation
                   *  reset from the id change. */}
                  {(page) => (
                    <PageTitleEditor page={page()} onRenamed={props.onRenamed} />
                  )}
                </Show>
              </h1>
            </div>
          }
        >
          {(fv) => (
            <>
              {/*
               * Zoom path (eyebrow). The leading crumb is the whole
               * page — click it to exit the zoom and return to the
               * journal/page; each ancestor crumb re-focuses that
               * block. The focused block itself is the title below,
               * so it isn't a crumb.
               */}
              <nav
                aria-label="Zoom path"
                class="mb-2 flex flex-wrap items-center gap-1 text-chrome-secondary text-(--color-outl-fg-dim)"
              >
                <button
                  type="button"
                  onClick={() => setAppState("focusBlockId", null)}
                  class="flex items-center gap-1.5 opacity-70 hover:opacity-100"
                  title="Back to page"
                >
                  <PageGlyph icon={appState.page?.icon} kind={appState.page?.kind} />
                  <span
                    class={
                      appState.page?.kind === "journal" ? "font-mono" : ""
                    }
                  >
                    {props.pageCrumbLabel()}
                  </span>
                </button>
                <For each={fv().breadcrumb}>
                  {(crumb) => (
                    <>
                      <span aria-hidden="true" class="opacity-40">
                        ›
                      </span>
                      <button
                        type="button"
                        onClick={() => setAppState("focusBlockId", crumb.id)}
                        class="max-w-[16rem] truncate opacity-70 hover:opacity-100"
                        title={crumb.text}
                      >
                        {crumb.text || "(empty)"}
                      </button>
                    </>
                  )}
                </For>
              </nav>

              {/* Title = the focused block itself, rendered the way
               *  every other surface renders a block — see
               *  `<ZoomTitle />` for why it is not `root.text`. */}
              <h1 class="text-[24px] font-semibold leading-[1.2] tracking-[-0.011em]">
                <ZoomTitle
                  root={fv().root}
                  onRefClick={props.onRefClick}
                  onTagClick={props.onTagClick}
                  onLinkClick={props.onLinkClick}
                />
              </h1>
            </>
          )}
        </Show>

        {/*
         * The page's own `key:: value` properties (`icon::`,
         * `type::`, …): one summary line, expandable to a stacked form
         * over the same editor the block chips use, because they are
         * the same data (issue #13). Hidden
         * while zoomed: the header is a *block* then, and page
         * metadata under a block title reads as the block's.
         */}
        <div class={inStream() ? "pb-2" : undefined}>
          <Show when={!props.focus() && !props.readOnly && page()}>
            <PagePropertyBand
              properties={appState.pageProperties}
              pageTitle={appState.page?.title ?? ""}
              tokens={appState.pagePropertyTokens}
              onRefClick={props.onRefClick}
              onCommit={props.onSetPageProperty}
              onError={(msg) => setAppState("lastError", msg)}
              chipClass="rounded bg-(--color-outl-fg)/8 px-1.5 py-0.5 text-chrome-secondary opacity-70 hover:opacity-100"
              inputClass="rounded border border-(--color-outl-accent)/50 bg-(--color-outl-bg) px-1.5 py-0.5 text-chrome-secondary outline-none"
            />
          </Show>
        </div>
      </div>
    </header>
  );
}
