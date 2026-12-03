/**
 * Find in page (`Cmd+F` / `Ctrl+F`): a bar over the outline whose
 * selection follows the first hit as you type.
 *
 * - **What it searches** is the raw text of the open page's rows (`todo`
 *   matches a `TODO ` prefix), only the zoomed subtree while zoomed
 *   (`visibleRoots()`, the rows `j` / `k` walk). Not properties, embeds
 *   or backlinks. One difference from the TUI, on purpose: zoomed, the
 *   TUI's zoom root is a row and is searched, while here it is the page
 *   heading (`<ZoomTitle />`), which no key can select, so like the
 *   page title it is not. Matching is `@outl/shared/find`, the declared
 *   mirror of `outl_md::find`.
 * - **Typing writes nothing.** A folded hit is counted and can be
 *   stepped to, but the preview stays on the origin; only `Enter`
 *   unfolds, in `acceptFind`.
 * - **One page walk per keystroke** (invariant 15), over the store's
 *   raw objects, so the walk subscribes to nothing per block. It re-runs
 *   on `outlineRevision` instead, which is how a peer reload under an
 *   open bar re-matches rather than keeping hits from the old page.
 *   The preview runs only when the current hit changes, and a step
 *   repaints only the current hit, never every row.
 * - **The bar owns the keyboard.** Every key is `stopPropagation`ed, so
 *   the window dispatcher never sees `↓` (it would move the selection
 *   too). That also means the dispatcher never `preventDefault`s for
 *   us: a second `Cmd/Ctrl+F` in the bar is kept from WebView2's own
 *   find box by the explicit `preventDefault` in `onKeyDown`, not by the
 *   `stopPropagation`.
 */
import { EMPTY_FIND, findInBlocks, landingIndex, stepIndex, type FindHit } from "@outl/shared/find";
import { SearchIcon } from "@outl/shared/icons";
import { createPageKey } from "@outl/shared/navigation";
import { createEffect, createMemo, createSignal, on, onCleanup, onMount, Show, untrack } from "solid-js";
import { unwrap } from "solid-js/store";

import {
  browserHighlights,
  clearFindPaint,
  NO_PAINT,
  paintCurrent,
  paintHits,
  type FindPaint,
} from "../lib/find-paint";
import {
  acceptFind,
  cancelFind,
  findOrigin,
  keepFind,
  previewHit,
  previewOrigin,
  registerFindInput,
  type FindOrigin,
} from "../lib/find-session";
import { appState, outlineRevision, visibleRoots } from "../lib/store";
import { BarButton, BarDivider, FloatingBar } from "./FloatingBar";

export function FindBar() {
  return <Show when={findOrigin()}>{(o) => <OpenFindBar origin={o()} />}</Show>;
}

function OpenFindBar(props: { origin: FindOrigin }) {
  const env = browserHighlights();
  const [query, setQuery] = createSignal("");
  /** The hit `↓` / `↑` stepped to, by identity, so a re-match keeps it
   *  when it survives. `null` lands from the origin again. */
  const [pinned, setPinned] = createSignal<{ blockId: string; start: number } | null>(null);
  let bar!: HTMLDivElement;
  let input!: HTMLInputElement;

  const result = createMemo(() => {
    outlineRevision();
    void appState.focusBlockId;
    const q = query();
    if (!q) return EMPTY_FIND;
    const o = props.origin;
    return untrack(() =>
      findInBlocks(unwrap(visibleRoots()), q, o.editingBlockId ?? o.selectedBlockId),
    );
  });

  const current = createMemo<number | null>(() => {
    const r = result();
    const p = pinned();
    if (p) {
      const i = r.hits.findIndex((h) => h.blockId === p.blockId && h.start === p.start);
      if (i >= 0) return i;
    }
    return landingIndex(r, props.origin.caret);
  });

  const currentHit = (): FindHit | null => {
    const i = current();
    return i === null ? null : (result().hits[i] ?? null);
  };

  // The row the preview selects, or `null` for "stay on the origin".
  // Keyed, so typing a query with no visible hit does not re-run the
  // origin's lookup on every keystroke, and run untracked (`on`), so
  // that lookup subscribes to no block.
  const previewed = createMemo(() => {
    const hit = currentHit();
    return hit && !hit.hidden ? hit.blockId : null;
  });
  createEffect(
    on(previewed, (id) => (id ? previewHit(id) : previewOrigin(props.origin))),
  );

  // Every hit is painted once per match (a keystroke, a reload); a step
  // only moves the current one. Effects, not memos: they run after the
  // render, so the rows a reload or an unfold mounted are in the DOM.
  const [painted, setPainted] = createSignal<FindPaint>(NO_PAINT);
  createEffect(() => setPainted(paintHits(result().hits, query(), env)));
  createEffect(() => paintCurrent(painted(), result().hits, currentHit(), env));

  // Keyed: every mutation reply assigns a fresh `PageMeta`, and only a
  // real navigation may close the bar.
  const pageId = createPageKey(() => appState.page, (p) => p.id);
  createEffect(on(pageId, keepFind, { defer: true }));

  const step = (forward: boolean) => {
    const hits = result().hits;
    const i = stepIndex(hits.length, current(), forward);
    if (i !== null) setPinned({ blockId: hits[i].blockId, start: hits[i].start });
  };

  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.isComposing) return;
    const key = e.key;
    if (key === "Escape") {
      e.preventDefault();
      cancelFind();
    } else if (key === "Enter") {
      e.preventDefault();
      void acceptFind(currentHit());
    } else if (key === "ArrowDown" || key === "ArrowUp" || key === "F3") {
      e.preventDefault();
      step(key === "ArrowDown" || (key === "F3" && !e.shiftKey));
    } else if ((e.metaKey || e.ctrlKey) && key.toLowerCase() === "f") {
      e.preventDefault();
      input.select();
    }
  };

  // A click anywhere else keeps the preview. A window that lost focus
  // (Cmd+Tab) did not leave the bar, so that one is ignored.
  const onFocusOut = (e: FocusEvent) => {
    const to = e.relatedTarget;
    if (to instanceof Node && bar.contains(to)) return;
    if (!document.hasFocus()) return;
    keepFind();
  };

  onMount(() => {
    queueMicrotask(() => input.focus());
    onCleanup(
      registerFindInput(() => {
        input.focus();
        input.select();
      }),
    );
  });
  onCleanup(() => clearFindPaint(env));

  const counter = () => {
    const r = result();
    if (!query()) return "";
    if (r.hits.length === 0) return "No matches";
    const i = current();
    const at = i === null ? "–" : String(i + 1);
    const folded = r.folded > 0 ? ` · ${r.folded} folded` : "";
    return `${at}/${r.hits.length}${folded}`;
  };

  // A press on the bar's own counter, icon or padding would blur the
  // input to `body`, which `onFocusOut` cannot tell from a click away.
  const onMouseDown = (e: MouseEvent) => {
    if (e.target !== input) e.preventDefault();
  };

  return (
    <FloatingBar
      ref={(el) => (bar = el)}
      role="search"
      onFocusOut={onFocusOut}
      onMouseDown={onMouseDown}
    >
      <SearchIcon class="ml-1.5 h-4 w-4 text-(--color-outl-fg-dim)" />
      <input
        ref={input}
        type="text"
        aria-label="Find in page"
        placeholder="Find in page"
        spellcheck={false}
        autocomplete="off"
        class="w-56 bg-transparent px-1.5 py-1 text-chrome text-(--color-outl-fg) outline-none placeholder:text-(--color-outl-fg-dim)"
        value={query()}
        onInput={(e) => {
          setPinned(null);
          setQuery(e.currentTarget.value);
        }}
        onKeyDown={onKeyDown}
      />
      <span
        aria-live="polite"
        data-testid="find-counter"
        class="min-w-12 px-1 text-right text-chrome-secondary whitespace-nowrap text-(--color-outl-fg-dim) tabular-nums"
      >
        {counter()}
      </span>
      <BarDivider />
      <BarButton label="↑" title="Previous match (↑)" onClick={() => step(false)} keepFocus />
      <BarButton label="↓" title="Next match (↓)" onClick={() => step(true)} keepFocus />
      <BarButton label="×" title="Close, staying on this match" onClick={keepFind} keepFocus />
    </FloatingBar>
  );
}
