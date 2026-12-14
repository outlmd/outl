import { Show, createEffect, createMemo, onCleanup, onMount } from "solid-js";

import { navRecorder } from "../lib/nav-history";
import { open } from "@tauri-apps/plugin-dialog";
import type { PageMeta } from "@outl/shared/api/types";

import {
  attachAsset,
  copyBlockEmbed,
  copyBlockRef,
  createBlock,
  deleteBlock,
  editBlock,
  importAssetFile,
  pasteMarkdown,
  pastePlain,
  pluginRun,
  pluginSyncHooks,
  runCodeBlock,
  setBlockCollapsed,
  splitBlock,
  toggleTodo,
  setBlockProperty,
} from "@outl/shared/api/commands";

import {
  findBlock,
  rawTextWithTodo,
  visualRangeSet,
} from "@outl/shared/outline";
import { createNativeSlashOps } from "@outl/shared/slash";
import { playPluginViews } from "../lib/plugin-views";
import {
  appendMarkdownToBlock,
  installFileDrop,
  joinAssetMarkdowns,
} from "@outl/shared/drag-drop";
import { setPageProperty } from "../lib/api";
import { spliceTextAtCaret } from "../lib/markdown-wrap";
import {
  appState,
  savedMarks,
  setAppState,
  visibleRoots,
  zoomView,
} from "../lib/store";
import { type BlockCallbacks } from "./BlockRow";
import { installBacklinksEffect } from "../lib/backlinks-effect";
import { createBlockDragSelect } from "../lib/block-drag-select";
import { copyBlockHandleToClipboard } from "../lib/clipboard-handlers";
import {
  applyView,
  handleLinkClick,
  handleOpenPage,
  handleRefClick,
  handleTagClick,
} from "../lib/outline-navigation";
import {
  applyViewIfCurrent,
  applyViewIfShown,
  clearEditingIfStill,
} from "../lib/view-guard";
import { installPageChangeEffect } from "../lib/page-change";
import { createCaretNavOps } from "./outline-caret-nav";
import { createPasteOps } from "./outline-paste";
import { createStructureOps } from "./outline-structure";
import { PageHeader } from "./PageHeader";
import { PluginPageView } from "./PluginPageView";
import { LiveDayBody } from "./LiveDayBody";
import { JournalStream } from "./JournalStream";
import { streamEnabled } from "@outl/shared/journal-stream";

/**
 * Center pane — title, breadcrumb, editable outline.
 *
 * Owns the editing state (which block has its textarea up) and
 * funnels every mutation through `outl-actions` via the shared
 * Tauri command wrappers. The optimistic refresh path is uniform:
 * every command returns a fresh `PageView` which we splat into the
 * store in one shot.
 */
export function OutlineView() {
  // `editingBlockId` and `selectedBlockId` live on the store so the
  // `outl-shortcuts` dispatcher can flip them from anywhere (Cmd+T,
  // `o`, `i`, `j/k`, …) without prop-drilling callbacks. Local
  // shorthand here keeps the JSX readable.
  const editingId = () => appState.editingBlockId;
  const setEditingId = (id: string | null) => setAppState("editingBlockId", id);

  // Per-page reset (selection, zoom) fires only on a page id change;
  // see `installPageChangeEffect` for why commits must not trigger it.
  installPageChangeEffect();

  // Backlinks are fetched on navigation, by `installBacklinksEffect`
  // (`lib/backlinks-effect.ts`). Its own module because the question it
  // answers — did the page actually change? — is answered by
  // `@outl/shared`'s key and had been answered wrong here with nothing
  // failing. The peer-reload path refetches explicitly
  // (`AppShell::refreshActivePage`) since it keeps the key.
  installBacklinksEffect();

  // `applyView` and the ref / tag / link / template-page handlers live
  // in `lib/outline-navigation.ts`, shared with the backlink rows, so a
  // click inside a block navigates the same way wherever it is drawn.

  /**
   * Memoised Visual-range membership set. Built once per
   * outline / anchor / cursor / mode change, then read O(1) by every
   * `<BlockRow />` via the `visualRangeSet` prop. The previous shape
   * called `isInVisualRange(id, anchor, cursor, outline)` per row,
   * which rebuilt `flattenVisible(blocks)` from scratch — N rows × N
   * DFS = O(N²) per Visual extension keystroke. On a 500-block page
   * the extension felt laggy by the third `j`.
   *
   * `null` outside vim-visual mode (most renders) so `<BlockRow />`
   * can short-circuit without touching the Set at all.
   */
  const visualSet = createMemo<Set<string> | null>(() => {
    if (appState.mode !== "vim-visual") return null;
    return visualRangeSet(
      appState.visualAnchorId,
      appState.selectedBlockId,
      visibleRoots(),
    );
  });

  /**
   * Zoom view (Roam/Workflowy focus): the focused block's subtree +
   * ancestor breadcrumb, or `null` when not zoomed — *or* when the
   * focused id left the outline, which the effect below then clears.
   *
   * `zoomView` (`lib/store.ts`) is the one owner of that resolution,
   * shared with `j` / `k` and with `<PageSections zoomed>`; the memo
   * keeps the walk to once per render, not once per reader.
   */
  const focus = createMemo(() => zoomView());

  // Self-heal a stale zoom target: `focusBlockId` still holds an id the
  // outline lost (peer delete / off-page move), so clear it and the full
  // page renders. An effect and not the memo, so the memo stays a pure
  // derivation (a `setAppState` inside one is a reactivity hazard).
  createEffect(() => {
    if (appState.focusBlockId && !focus()) {
      // Not a navigation: keep it out of the back stack.
      const heal = () => setAppState("focusBlockId", null);
      const nav = navRecorder();
      if (nav) nav.suppress(heal);
      else heal();
    }
  });

  /** Blocks to render in the outline body — the same ones `j` / `k`
   *  walk (`visibleRoots`, `lib/store.ts`). Memoised because three
   *  readers call it per render and the zoom slice is an O(page) walk. */
  const rootBlocks = createMemo(visibleRoots);

  async function handleError<T>(promise: Promise<T>): Promise<T | undefined> {
    try {
      return await promise;
    } catch (e) {
      setAppState("lastError", e instanceof Error ? e.message : String(e));
      return undefined;
    }
  }

  /** Paste: flush the draft, run the command, fold the reply back into
   *  the editor. See `./outline-paste`. */
  const pasteOps = createPasteOps({
    pageId: () => appState.page?.id,
    editingId,
    applyView: applyViewIfShown,
    handleError,
  });

  /** An arrow key stepping off the edge of the block being edited.
   *  See `./outline-caret-nav`. */
  const caretNavOps = createCaretNavOps({
    navBlocks: rootBlocks,
    setCaretIntent: (offset) => setAppState("caretIntent", offset),
    setSelectedBlockId: (id) => setAppState("selectedBlockId", id),
    setEditingId,
  });

  /** `/template`, `/upload` and `/quote` — the slash rows that are
   *  this client's own rather than a plugin's. See
   *  `@outl/shared/slash`. */
  const nativeSlashOps = createNativeSlashOps({
    pageId: () => appState.page?.id,
    selectedBlockId: () => appState.selectedBlockId,
    applyView: applyViewIfShown,
    handleError,
    setLastError: (message) => setAppState("lastError", message),
    attachFile: () => attachFile(),
  });

  /** Tab / Shift-Tab indent and outdent. See `./outline-structure`. */
  const structureOps = createStructureOps({
    pageId: () => appState.page?.id,
    applyView: applyViewIfShown,
    handleError,
    setSelectedBlockId: (id) => setAppState("selectedBlockId", id),
    setEditingId,
  });

  /** Drag across rows / Shift+click select blocks (`lib/block-drag-select.ts`). */
  let mainRef: HTMLElement | undefined, scrollerRef: HTMLDivElement | undefined;
  const dragSelect = createBlockDragSelect({ root: () => mainRef, scroller: () => scrollerRef });
  onCleanup(() => dragSelect.dispose());

  const cb: BlockCallbacks = {
    onStartEdit: (id) => {
      // A click ending a text selection, a block drag or a Shift+click is not an edit.
      if (!dragSelect.allowEdit(id)) return;
      // Sync the selection cursor with whatever the user clicked so
      // `j/k` pick up from there instead of teleporting back to the
      // last vim-driven cursor.
      setAppState("selectedBlockId", id);
      setEditingId(id);
    },
    onRunPluginCommand: async (pluginId, commandId) => {
      // This client's own rows (`/template`, `/upload`, `/quote`) ride
      // the plugin popup under a reserved sentinel `plugin_id`. See
      // `@outl/shared/slash`.
      if (await nativeSlashOps.run(pluginId, commandId)) return;
      // Same dispatch the `⧉` PluginPalette runs: surface the command's
      // notifications / errors on the status line, re-render from the
      // returned view, and play any `ui-render` overlays.
      const reply = await handleError(
        pluginRun(pluginId, commandId, appState.page?.id ?? null),
      );
      if (!reply) return;
      for (const note of reply.notifications) setAppState("lastError", note);
      for (const err of reply.errors) {
        setAppState("lastError", `plugin: ${err}`);
      }
      if (reply.view) applyViewIfShown(reply.view);
      playPluginViews(reply.views);
    },
    onCommit: async (id, text) => {
      const pageId = appState.page?.id;
      if (!pageId) return;
      const view = await handleError(editBlock(pageId, id, text));
      // A reply for a page the user already left must not put it back
      // on screen, nor drop the edit they started elsewhere meanwhile.
      if (view && applyViewIfCurrent(pageId, view)) savedMarks.mark(id);
      clearEditingIfStill(id);
      // Plugin `onOp` hooks run OFF the input path — fire-and-forget, no
      // `await`. `sync_hooks` runs the 2 plugins' JS through Boa (tens of
      // ms even in release) and blocking the commit on it stole that time
      // from the next keystroke. It dispatches EVERY op since the host's
      // last sweep, so catching it a beat later still picks up structural
      // ops (indent / move / delete). The re-render / confetti overlay
      // land whenever the hook resolves. Async-by-default (see the outl
      // async-writes principle): nothing the user waits on runs a plugin.
      void handleError(pluginSyncHooks(pageId)).then((hooked) => {
        if (hooked?.view) applyViewIfCurrent(pageId, hooked.view);
        for (const err of hooked?.errors ?? []) setAppState("lastError", err);
        if (hooked) playPluginViews(hooked.views);
      });
    },
    onEnter: async (id, text, caretChars) => {
      const pageId = appState.page?.id;
      if (!pageId) return;
      // Commit the in-flight draft first so the workspace holds the text
      // we're about to split, then split at the caret (issue #184). The
      // head stays in this block, the tail moves into a new sibling
      // below; the backend returns the sibling's id so we drop straight
      // into edit mode on it. A caret at the end yields an empty sibling
      // (the old "Enter appends a block below" behaviour), so this one
      // path covers both. We used to find the new block by diffing the
      // outline, which mis-fired when the host block had children.
      await handleError(editBlock(pageId, id, text));
      const reply = await handleError(splitBlock(pageId, id, caretChars));
      if (!reply) return;
      // Stale reply: the user moved to another page mid-split. The split
      // is already in the log; do not drag focus back to the old page.
      if (!applyViewIfCurrent(pageId, reply.view)) return;
      // The sibling carries the tail — land the caret at its start.
      setAppState("caretIntent", "start");
      setEditingId(reply.new_id);
    },
    onCreateBefore: async (id, text) => {
      const pageId = appState.page?.id;
      if (!pageId) return;
      // Commit the in-flight edit first, then create the sibling
      // before it. `beforeId` lets the backend pick the fractional
      // index; we focus the freshly-minted block via its returned id
      // (same pattern as `onEnter`).
      await handleError(editBlock(pageId, id, text));
      const reply = await handleError(
        createBlock(pageId, { beforeId: id, text: "" }),
      );
      if (!reply) return;
      if (!applyViewIfCurrent(pageId, reply.view)) return;
      setAppState("selectedBlockId", reply.new_id);
      setEditingId(reply.new_id);
    },
    resolveCaretExit: caretNavOps.resolveCaretExit,
    openCaretLanding: caretNavOps.openCaretLanding,
    ...structureOps,
    onDeleteEmpty: async (id) => {
      const pageId = appState.page?.id;
      if (!pageId) return;
      const view = await handleError(deleteBlock(pageId, id));
      if (view) applyViewIfCurrent(pageId, view);
      clearEditingIfStill(id);
    },
    onToggleTodo: async (id) => {
      const pageId = appState.page?.id;
      if (!pageId) return;
      const view = await handleError(toggleTodo(pageId, id));
      if (view) applyViewIfCurrent(pageId, view);
    },
    onToggleCollapsed: async (id, collapsed) => {
      const pageId = appState.page?.id;
      if (!pageId) return;
      const view = await handleError(setBlockCollapsed(pageId, id, collapsed));
      if (view) applyViewIfCurrent(pageId, view);
    },
    onPasteMarkdown: (id, caret, text, hostText) =>
      pasteOps.run(id, hostText, (page) => pasteMarkdown(page, id, caret, text)),
    onPastePlain: (id, caret, text, hostText) =>
      pasteOps.run(id, hostText, (page) => pastePlain(page, id, caret, text)),
    onRunCodeBlock: async (id) => {
      const pageId = appState.page?.id;
      if (!pageId) return;
      const reply = await handleError(runCodeBlock(pageId, id));
      if (!reply) return;
      applyViewIfCurrent(pageId, reply.view);
      if (reply.error) {
        setAppState("lastError", `${reply.language}: ${reply.error}`);
      }
    },
    onSetProperty: (blockId: string, key: string, value: string) => {
      const page = appState.page?.id;
      if (!page) return;
      // Returned, not fire-and-forget: the editor reports a rejection
      // (an empty key, a backend refusal) instead of repainting the
      // chip as if the write landed.
      return setBlockProperty(page, blockId, key, value).then((view) => void applyViewIfShown(view));
    },
    onRefClick: handleRefClick,
    onTagClick: handleTagClick,
    onLinkClick: handleLinkClick,
    onOpenPage: handleOpenPage,
    // The bullet's right-click menu. Same round-trip the `CopyBlockRef`
    // / `CopyBlockEmbed` chords take, down to the clipboard write, so a
    // menu row and a chord cannot drift; only the error sink differs,
    // and `handleError` is `safeCall` under another name.
    onCopyBlockRef: (id) => {
      void copyBlockHandleToClipboard(handleError(copyBlockRef(id)));
    },
    onCopyBlockEmbed: (id) => {
      void copyBlockHandleToClipboard(handleError(copyBlockEmbed(id)));
    },
    onFocusBlock: (id) => {
      // Zoom into the clicked block. Also sync the selection cursor so
      // `j/k` pick up inside the focused subtree.
      setAppState("selectedBlockId", id);
      setAppState("focusBlockId", id);
    },
  };

  /** Write a page-level property, refreshing the view on success.
   *  Rejections propagate to the editor, which surfaces them — a page
   *  property that silently failed to save is the same defect the
   *  block chips already fixed. */
  function setPagePropertyOnCurrent(key: string, value: string) {
    const pageId = appState.page?.id;
    if (!pageId) return;
    return setPageProperty(pageId, key, value).then((view) => void applyViewIfShown(view));
  }

  async function addFirstBlock() {
    const pageId = appState.page?.id;
    if (!pageId) return;
    // When zoomed into a leaf, the empty body is *inside* the focused
    // block, so the first block must be created as its child — not at
    // the page root.
    const parentId = appState.focusBlockId;
    const reply = await handleError(
      createBlock(pageId, { afterId: null, parentId, text: "" }),
    );
    if (reply) applyViewIfShown(reply.view);
  }

  /**
   * Import a file (PDF, image, …) via the OS file picker and attach its
   * link as a new block after the selection (or at the page end). The
   * backend copies it into `<root>/assets/` and returns the refreshed
   * view; outl never renders the file — the link opens it in the OS
   * default app on click.
   */
  async function attachFile() {
    const pageId = appState.page?.id;
    if (!pageId) return;
    const selected = await open({ multiple: false, directory: false });
    // A cancelled dialog resolves `null`; a single pick is a string.
    if (typeof selected !== "string") return;
    const view = await handleError(
      attachAsset(selected, pageId, appState.selectedBlockId ?? undefined),
    );
    if (view) applyViewIfShown(view);
  }

  /**
   * Handle an OS file drag-drop onto the outline (drag a PDF / image
   * from Finder and drop it on a line). Each dropped file is imported
   * into `<root>/assets/` via `importAssetFile` (content-addressed,
   * idempotent, size-capped) and its ready-to-insert markdown link is
   * placed in the **target block** — the block under the drop, else the
   * current selection / edit cursor, else a fresh block at the page end.
   *
   * Insertion respects an in-flight edit: dropping onto the block being
   * edited splices the link into its textarea at the caret (so the
   * user's unsaved draft isn't clobbered); any other block is edited
   * through the op log via `editBlock`. Import failures (oversized file,
   * …) surface on the status line and are skipped — a bad file never
   * aborts the drop.
   */
  async function handleFileDrop(paths: string[], targetId: string | null) {
    const pageId = appState.page?.id;
    if (!pageId || paths.length === 0) return;
    // Import every dropped file (best-effort — a rejected file surfaces
    // on the status line and is skipped, the rest still land).
    const markdowns: string[] = [];
    for (const path of paths) {
      const asset = await handleError(importAssetFile(path));
      if (asset) markdowns.push(asset.markdown);
    }
    const combined = joinAssetMarkdowns(markdowns);
    if (!combined) return; // every import failed — error already surfaced

    // Resolve the target block: the drop-on block wins, else the current
    // selection, else the block being edited.
    const blockId =
      targetId ?? appState.selectedBlockId ?? appState.editingBlockId;

    // Dropping onto the block being edited: splice into its live textarea
    // at the caret so the in-flight draft is preserved.
    if (blockId && blockId === appState.editingBlockId) {
      const ta = document.querySelector<HTMLTextAreaElement>(
        `textarea[data-block-id="${CSS.escape(blockId)}"]`,
      );
      if (ta) {
        spliceTextAtCaret(ta, combined);
        return;
      }
    }

    // A resolved, non-editing block: append the link to its text.
    if (blockId) {
      const node = findBlock(appState.outline, blockId);
      if (node) {
        const view = await handleError(
          editBlock(
            pageId,
            blockId,
            appendMarkdownToBlock(rawTextWithTodo(node), combined),
          ),
        );
        if (view) applyViewIfShown(view);
        return;
      }
    }

    // No target block at all: create a fresh block at the page end.
    const reply = await handleError(createBlock(pageId, { text: combined }));
    if (reply) applyViewIfShown(reply.view);
  }

  // Wire OS file drag-drop once the outline mounts. `onDragDropEvent`
  // resolves a Promise<UnlistenFn>; we drop the listener on unmount. The
  // `dropTargetBlockId` store field drives the per-row hover highlight.
  onMount(async () => {
    let unlisten: (() => void) | undefined;
    try {
      unlisten = await installFileDrop({
        onEnter: (id) => setAppState("dropTargetBlockId", id),
        onOver: (id) => setAppState("dropTargetBlockId", id),
        onLeave: () => setAppState("dropTargetBlockId", null),
        onDrop: async (paths, id) => {
          setAppState("dropTargetBlockId", null);
          await handleFileDrop(paths, id);
        },
      });
    } catch (e) {
      setAppState("lastError", e instanceof Error ? e.message : String(e));
    }
    onCleanup(() => unlisten?.());
  });

  /** Human label for the page crumb in the zoom path — the journal's
   *  ISO slug or a regular page's title (falling back to its slug). */
  function pageCrumbLabel(): string {
    const page = appState.page;
    if (!page) return "";
    return page.kind === "journal" ? page.slug : page.title || page.slug;
  }

  const liveBody = (inStream: boolean) => (
    <LiveDayBody
      rootBlocks={rootBlocks}
      editingId={editingId}
      visualSet={visualSet}
      cb={cb}
      zoomed={() => focus() !== null}
      inStream={inStream}
      onAddFirstBlock={addFirstBlock}
      onOpenPage={(slug) => void handleRefClick(slug)}
    />
  );

  // A page with a `type::` may be drawn by a plugin. The wrapper asks the
  // host and only takes over when a view comes back; until then (and when
  // none does) it is the outline, still editable.
  const pluginPageType = () => (appState.page?.page_type ?? "").trim().toLowerCase();
  const pluginPageBody = () => (
    <Show when={pluginPageType() ? appState.page : null} fallback={liveBody(false)}>
      {(page) => (
        <PluginPageView
          slug={page().slug}
          pageType={pluginPageType()}
          onRun={(run) => {
            if (run.errors.length > 0) setAppState("lastError", run.errors.join("; "));
            if (run.view) applyView(run.view);
            playPluginViews(run.views);
          }}
        >
          {liveBody(false)}
        </PluginPageView>
      )}
    </Show>
  );

  const pageHeader = (o: { page?: PageMeta; readOnly: boolean; placement: "pinned" | "first" | "next" }) => (
    <PageHeader
      focus={focus}
      pageCrumbLabel={pageCrumbLabel}
      onAttachFile={() => void attachFile()}
      onRefClick={(t) => void handleRefClick(t)}
      onTagClick={handleTagClick}
      onLinkClick={handleLinkClick}
      onSetPageProperty={(k, v) => void setPagePropertyOnCurrent(k, v)}
      onRenamed={applyView}
      page={o.page}
      readOnly={o.readOnly}
      placement={o.placement}
    />
  );

  // The stream is on unless this device turned it off, and only for a
  // journal day that is not zoomed (the same condition as `BracketWalk::at`).
  const streamActive = createMemo(
    () => streamEnabled() && appState.page?.kind === "journal" && focus() === null,
  );

  return (
    // `min-w-0 min-h-0` is what makes the inner `overflow-y-auto`
    // actually constrain to the viewport. Two defaults bite here:
    //
    //   * Grid items default to `min-width: auto`, which means
    //     "as wide as my content's natural width". A row with
    //     `BUSER-DJANGO-KX9` or `((blk-XXXXXX))` then pushes the
    //     whole main column wider than the window and the body's
    //     `overflow: hidden` clips it. `min-w-0` lifts that floor
    //     so the grid cell can shrink to the viewport and the
    //     inline tokens wrap inside their column.
    //   * Flex children default to `min-height: auto`, which makes
    //     the `flex-1 overflow-y-auto` block expand to fit instead
    //     of scrolling. `min-h-0` is the matching unlock.
    //
    // Classic Tailwind/flexbox/grid pitfall on both axes; the two
    // unlocks pair.
    <main ref={mainRef} class="flex h-full min-h-0 min-w-0 flex-col outline-none" data-outl-region="outline" tabIndex={-1}>
      {/* In the stream every day carries its own header and it scrolls with
          the day; the pinned one is for a single page. */}
      <Show when={!streamActive()}>{pageHeader({ readOnly: false, placement: "pinned" })}</Show>

      <div ref={scrollerRef} class={`outl-cursor-room min-w-0 flex-1 overflow-y-auto px-12 pb-6 ${streamActive() ? "" : "pt-1"}`} data-outl-scroller
        onPointerDown={(e) => dragSelect.onPointerDown(e)} onMouseDown={(e) => dragSelect.onMouseDown(e)}>
        <div class="outl-reading mx-auto w-full max-w-3xl">
          {/* The one place that picks the body: the journal stream, or the
              single live day (zoomed, not a journal, or the stream turned off). */}
          <Show
            when={streamActive()}
            fallback={pluginPageBody()}
          >
            <JournalStream scroller={() => scrollerRef} live={() => liveBody(true)} header={pageHeader} />
          </Show>
        </div>
      </div>
      {/* The error surface is the top-right `<ErrorToast />` (mounted in
       *  AppShell). A base banner here sat under the fixed ChromeToggleBar
       *  and got covered — issue moved it to the notification corner. */}
    </main>
  );
}
