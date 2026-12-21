/**
 * `createNativeSuggester(deps)` — the chip strip above the keyboard.
 *
 * Two halves, moved out of `Journal.tsx` and split into branches:
 *
 * - **Publish.** An effect reads the active textarea and the draft,
 *   asks each branch in order whether the caret sits in its trigger,
 *   and publishes the first answer through `setNativeSuggesterState`.
 *   UIKit polls `window.__outlSuggesterState` every 150 ms while the
 *   keyboard is up (`main.mm` → `OutlSuggestView`); Android's
 *   `<SuggesterStrip />` reads the same state as a signal.
 * - **Pick.** A tap calls `window.__outlSuggesterPicked(slug, kind)`,
 *   and the first branch whose `pick` claims the chip splices it in.
 *
 * Branch order is `deps.leading` (the `/` menu), then `:shortcode`
 * emoji, then `[[ref` / `#tag` / `@mention`. Emoji goes before ref
 * because both can be open at one caret: a `:` typed inside a stray
 * `[[…` would otherwise stay invisible.
 *
 * **Call it synchronously inside the component owner, before any
 * `await`.** Solid loses the owner across an `await`, so an effect
 * created after one never tracks and its cleanup never runs. That is
 * exactly what made the ref autocomplete look broken on iOS once:
 * state was published once and never again as the user typed.
 *
 * Deps are accessors, never values: a destructured prop freezes at
 * first render in Solid, and the same rule governs a dependency object.
 */

import { createEffect, onCleanup } from "solid-js";

import {
  openRef,
  searchEmojis,
  searchPages,
  searchPersons,
} from "@outl/shared/api/commands";
import {
  applyEmojiSuggestion,
  applySuggestion,
  detectEmojiContext,
  detectRefContext,
  withCreateNewPersonCandidate,
} from "@outl/shared/autocomplete";
import {
  HIDE_MESSAGE,
  type SuggesterMessage,
  buildEmojiShowMessage,
  buildShowMessage,
  registerPickedCallback,
  setNativeSuggesterState,
} from "../lib/native-suggester";
import { parkCaret, spliceText } from "../lib/textarea";

/** An open trigger at the caret: what to publish, and how to tell it
 *  from the last one published. */
export interface SuggestQuery {
  /** Dedup key, prefixed by the branch (`emoji:ta`, `page:fo`). The
   *  same key twice in a row is not fetched again. */
  key: string;
  /** Fetch the chips. Resolve `HIDE_MESSAGE` when nothing matched. */
  load: () => Promise<SuggesterMessage>;
  /**
   * Chips that need a slower source (a plugin host). Asked once `load` has
   * published; a message replaces the strip while this query is still the
   * current one, `null` leaves it as it is. Never delays `load`.
   */
  later?: () => Promise<SuggesterMessage | null>;
}

/** One kind of trigger the strip answers. */
export interface SuggesterBranch {
  /** The open trigger at `cursor` in `value`, or `null` when this
   *  branch has nothing to say there and the next one should ask. */
  detect: (value: string, cursor: number) => SuggestQuery | null;
  /** Splice a tapped chip. Return `true` when this branch owned the
   *  chip's `kind`, so no later branch sees it. */
  pick?: (el: HTMLTextAreaElement, slug: string, kind: string) => boolean;
  /** The edit session ended (no block in Insert, or no textarea):
   *  drop anything held for it, so the next session starts fresh. */
  reset?: () => void;
}

export interface NativeSuggesterDeps {
  /** The textarea in Insert, or `null`. */
  activeTextarea: () => HTMLTextAreaElement | null;
  /** The draft. Read so the effect re-runs on every keystroke. */
  draft: () => string;
  /** The block in Insert; the strip clears when it is `null`. */
  editingId: () => string | null;
  setDraft: (value: string) => void;
  /** Branches asked before emoji and ref, in order. */
  leading?: SuggesterBranch[];
}

/**
 * Write `[openIndex, replaceEnd)` → the completion's slice, through
 * `spliceText` + `parkCaret` rather than `el.value = …`: the Solid
 * `value=` binding resets an assigned caret on iOS. The second
 * `parkCaret` beats the re-binding that `setDraft` triggers.
 * Exported for the `/` branch (`Journal.slash.ts`), which splices the
 * same way.
 */
export function applyCompletion(
  el: HTMLTextAreaElement,
  setDraft: (value: string) => void,
  openIndex: number,
  replaceEnd: number,
  result: { value: string; caret: number },
) {
  const insert = result.value.slice(openIndex, result.caret);
  spliceText(el, openIndex, replaceEnd, insert);
  parkCaret(el, result.caret);
  setDraft(el.value);
  parkCaret(el, result.caret);
  setNativeSuggesterState(null);
}

function emojiBranch(setDraft: (value: string) => void): SuggesterBranch {
  return {
    detect(value, cursor) {
      const ctx = detectEmojiContext(value, cursor);
      if (!ctx) return null;
      return {
        key: `emoji:${ctx.query}`,
        // `limit: 8` mirrors every other client's autocomplete cap so
        // the chip strip doesn't overflow on long substring queries.
        load: async () => {
          const hits = await searchEmojis(ctx.query, 8);
          return hits.length === 0 ? HIDE_MESSAGE : buildEmojiShowMessage(hits);
        },
      };
    },
    // The chip carries the shortcode. `applyEmojiSuggestion` keeps the
    // disk form the canonical `:shortcode:` literal.
    pick(el, slug, kind) {
      if (kind !== "emoji") return false;
      const ctx = detectEmojiContext(el.value, el.selectionStart ?? 0);
      if (!ctx) return true;
      const result = applyEmojiSuggestion(el.value, ctx, slug);
      applyCompletion(el, setDraft, ctx.openIndex, ctx.replaceEnd, result);
      return true;
    },
  };
}

function refBranch(setDraft: (value: string) => void): SuggesterBranch {
  return {
    detect(value, cursor) {
      const ctx = detectRefContext(value, cursor);
      // `page`/`tag` → every page (a tag *is* one); `mention` → persons.
      // `((block` is not here: the bridge speaks `PageMeta` (issue #15).
      if (!ctx || ctx.kind === "block") return null;
      const mention = ctx.kind === "mention";
      return {
        key: `${ctx.kind}:${ctx.query}`,
        load: async () => {
          const fetcher = mention ? searchPersons : searchPages;
          const items = await fetcher(ctx.query);
          // Create-new affordance for mentions — shared with desktop
          // via `@outl/shared/autocomplete::withCreateNewPersonCandidate`.
          const finalItems = mention
            ? withCreateNewPersonCandidate(items, ctx.query)
            : items;
          return finalItems.length === 0
            ? HIDE_MESSAGE
            : buildShowMessage(finalItems, ctx);
        },
      };
    },
    // Last branch: every chip kind nobody claimed is a ref.
    pick(el, slug) {
      const ctx = detectRefContext(el.value, el.selectionStart ?? 0);
      if (!ctx) return true;
      // Mention sugar: materialise the person page in the backend
      // (fire-and-forget) so the inserted `[[@title]]` link resolves
      // on subsequent loads. Idempotent — `open_or_create_by_ref`
      // strips the `@`, sets `type:: person` on a fresh page, and
      // returns the existing node otherwise. Same policy desktop +
      // TUI apply on the same gesture.
      if (ctx.kind === "mention") {
        void openRef(`@${slug}`).catch((e) => {
          console.warn("openRef for mention failed:", e);
        });
      }
      // The pure helper owns the result (e.g. `[[` vs `((`), so its
      // semantics stay one place.
      const result = applySuggestion(el.value, ctx, slug);
      applyCompletion(el, setDraft, ctx.openIndex, ctx.replaceEnd, result);
      return true;
    },
  };
}

export function createNativeSuggester(deps: NativeSuggesterDeps): void {
  const branches = [
    ...(deps.leading ?? []),
    emojiBranch(deps.setDraft),
    refBranch(deps.setDraft),
  ];

  const cleanup = registerPickedCallback((slug, kind) => {
    const el = deps.activeTextarea();
    if (!el) return;
    for (const b of branches) {
      if (b.pick?.(el, slug, kind)) return;
    }
  });
  onCleanup(cleanup);

  let queryToken = 0;
  let lastQuery: string | null = null;
  function clear() {
    if (lastQuery === null) return;
    setNativeSuggesterState(null);
    lastQuery = null;
  }

  createEffect(() => {
    const el = deps.activeTextarea();
    const text = deps.draft();
    if (!el || !deps.editingId()) {
      clear();
      for (const b of branches) b.reset?.();
      return;
    }
    const cursor = el.selectionStart ?? text.length;
    let query: SuggestQuery | null = null;
    for (const b of branches) {
      query = b.detect(el.value, cursor);
      if (query) break;
    }
    if (!query) {
      clear();
      return;
    }
    if (query.key === lastQuery) return;
    lastQuery = query.key;
    const token = ++queryToken;
    void query.load().then((msg) => {
      // A newer query overtook this one while it was in flight.
      if (token !== queryToken) return;
      setNativeSuggesterState(msg);
      void query.later?.().then((more) => {
        if (more && token === queryToken) setNativeSuggesterState(more);
      });
    });
  });
}
