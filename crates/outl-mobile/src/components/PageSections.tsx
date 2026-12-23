import { JSX, Show } from "solid-js";

import type { Backlink, PageBacklinks, PageMeta } from "@outl/shared/api/types";
import { NamespaceMentions, NestedPages } from "@outl/shared/namespace";
import { lateSectionVisible } from "@outl/shared/outline";
import { FirstRunTips } from "@outl/shared/polish";

import { BacklinksSection } from "./BacklinksSection";
import { UnlinkedReferencesSection } from "./UnlinkedReferencesSection";
import type { BacklinkCommit } from "./BacklinksSection.row-ops";

export interface PageSectionsProps {
  /**
   * The lazy `page_backlinks` reply for the page on screen, or
   * `undefined` when there is no answer for it yet.
   *
   * `undefined` is the contract, and the host is what makes it true:
   * Solid's `createResource` keeps its last value through a source
   * change, so `Journal.tsx` blanks it while `loading` rather than
   * leaving the **previous** page's rows under the new page.
   */
  backlinks: PageBacklinks | undefined;
  /** The open page. Its kind decides whether an empty backlinks box shows. */
  page: PageMeta | undefined;
  /** Flip newest ⇄ oldest; the host persists it and swaps the reply in. */
  onToggleOrder: () => void;
  /** Remove one filter clause (the ×); the host writes and swaps the reply in. */
  onRemoveFilterClause?: (index: number) => void | Promise<void>;
  /**
   * A mutation through a backlink row landed, naming the page it landed
   * on. Everything that follows is the host's (`Journal.backlinks.ts`):
   * the rows are swapped in place rather than refetched, and
   * `backlinkCommitPlan` decides whether the reply may be installed as
   * the open page's view. This component only forwards the fact — it is
   * deliberately not given the open page's id to compare against.
   */
  onEditCommitted: (commit: BacklinkCommit) => void | Promise<void>;
  /** A refusal from a backlink commit. Nothing was written. */
  onError: (message: string) => void;
  /** Navigate to a page. `kind` routes journals to the journal opener. */
  onOpenPage: (slug: string, kind: PageMeta["kind"]) => void;
  /** `[[ref]]`, `#tag` and link taps inside a backlink row or its
   *  breadcrumb: the outline's own handlers, so they navigate. */
  onRefClick?: (target: string) => void;
  onTagClick?: (tag: string) => void;
  onLinkClick?: (href: string) => void;
  /** Tap on a backlink's breadcrumb: open its page at the crumb's block. */
  onJumpToCrumb?: (link: Backlink) => void;
  /** The page holds only empty blocks: show the first-run tips. */
  blank?: boolean;
  /** The outline is zoomed into a block, so none of this is on screen
   *  (see below). Passed in rather than re-resolved here, so this and
   *  the outline body cannot disagree about whether the page is
   *  zoomed. */
  zoomed?: boolean;
}

/**
 * Everything that renders **below** the outline, in order — the mobile
 * twin of the desktop's `PageSections`.
 *
 * Sections that look alike and answer different questions, which
 * is why they sit together here rather than one inside the other:
 *
 * - **Backlinks** — blocks that point *at* this page.
 * - **Unlinked references** — blocks naming this page in plain text.
 *   Collapsed on every page; nothing is scanned until expanded.
 * - **Nested pages** — pages that live *under* this one's namespace
 *   (`os` → `os/linux`, issue #275).
 *
 * The backlinks box renders even when empty on a regular page, so a
 * newcomer discovers that pages can cite each other; journals stay
 * hidden when empty, because the daily flow is busy enough without an
 * empty box every day. Nested pages render nothing when there are
 * none — there is no concept to discover in an empty list.
 *
 * **"Empty" is an answer, never a guess.** `lateSectionVisible`
 * (`@outl/shared/outline`) owns that rule and the measurement behind
 * it; this is the surface it was written for. Until the scan replies,
 * every section here draws nothing — the box that said "No backlinks
 * yet" over a scan still running was telling the user something it
 * then took back.
 *
 * **None of it renders while the outline is zoomed into a block.**
 * Every section here answers a question about the *page*, and under a
 * zoom the header is a block — so the page's backlinks sitting beneath
 * a block title read as that block's, which is a wrong answer and not
 * merely a distracting one. Zooming is a request for one subtree and
 * nothing else (Roam / Workflowy "focus"). The desktop's twin hides the
 * same three, and `Journal.tsx` hides the page's `key:: value` row for
 * the same reason.
 */
export function PageSections(props: PageSectionsProps): JSX.Element {
  return (
    <Show when={!props.zoomed}>
      <Show when={props.blank}>
        <div class="px-5 pt-8">
          <FirstRunTips client="mobile" />
        </div>
      </Show>
      <Show
        when={lateSectionVisible({
          answered: props.backlinks !== undefined,
          // The pre-filter total, so a journal whose rows are all filtered
          // out keeps its section and with it the way to clear the filter.
          count: props.backlinks?.backlinks_total ?? props.backlinks?.backlinks.length ?? 0,
          // A regular page keeps the discoverability box once the scan
          // says zero; a journal does not.
          keepWhenEmpty: props.page?.kind === "page",
        })}
      >
        <BacklinksSection
          backlinks={props.backlinks?.backlinks ?? []}
          order={props.backlinks?.backlinks_order ?? "newest"}
          total={props.backlinks?.backlinks_total}
          filter={props.backlinks?.backlinks_filter}
          onRemoveFilterClause={props.onRemoveFilterClause}
          onToggleOrder={props.onToggleOrder}
          onEditCommitted={props.onEditCommitted}
          onError={props.onError}
          onRefClick={props.onRefClick}
          onTagClick={props.onTagClick}
          onLinkClick={props.onLinkClick}
          onJumpToCrumb={props.onJumpToCrumb}
          onJump={(link) => {
            const source = link.source_page;
            if (source) props.onOpenPage(source.slug, source.kind);
          }}
        />
      </Show>

      <UnlinkedReferencesSection
        page={props.page}
        onEditCommitted={props.onEditCommitted}
        onOpenPage={props.onOpenPage}
        onRefClick={props.onRefClick}
        onTagClick={props.onTagClick}
        onLinkClick={props.onLinkClick}
        onJumpToCrumb={props.onJumpToCrumb}
      />

      <NestedPages
        class="px-5 pt-4"
        headerClass="min-h-11"
        children={props.backlinks?.namespace_children ?? []}
        // Always a regular page: `outl_actions::namespace::descendants`
        // filters journals out, pinned by `a_journal_is_never_nested`.
        onOpen={(slug) => props.onOpenPage(slug, "page")}
      />

      <NamespaceMentions
        class="px-5 pt-4"
        headerClass="min-h-11"
        backlinks={props.backlinks?.namespace_backlinks ?? []}
        total={props.backlinks?.namespace_backlinks_total ?? 0}
        onOpen={(slug) => props.onOpenPage(slug, "page")}
      />
    </Show>
  );
}
