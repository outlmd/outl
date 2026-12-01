/**
 * `[[page]]` completion over a property value field.
 *
 * Moved out of `PropertyEditor.tsx` unchanged when that file approached
 * the size ratchet; the editor owns the inputs, this owns the popup
 * state and the search → accept chain.
 */

import { createSignal } from "solid-js";

import { applySuggestion, detectRefContext } from "@outl/shared/autocomplete";
import { searchPages } from "@outl/shared/api/commands";
import type { PageMeta } from "@outl/shared/api/types";

import { isTabKey } from "../lib/key-normalize";

/**
 * A `[[page]]` suggestion open over a value field.
 *
 * Property *values* are overwhelmingly refs — measured at 87% of them
 * on a real graph (issue #13) — so a plain text field here means the
 * common case is typing a page name from memory with nothing checking
 * it. This reuses the same `detectRefContext` → `searchPages` →
 * `applySuggestion` chain the block editor uses, so the trigger, the
 * accept and the `[[…]]` wrapping cannot drift from it.
 */
export interface ValueSuggest {
  /** Which field is open: the inline chip editor, or the add row. */
  field: "edit" | "add";
  hits: PageMeta[];
  index: number;
}

export function createValueSuggest(setters: {
  setDraft: (value: string) => void;
  setNewValue: (value: string) => void;
}) {
  const [valueSuggest, setValueSuggest] = createSignal<ValueSuggest | null>(null);
  let valueSearchToken = 0;

  /** Run the ref-completion chain over a value field's current text.
   *
   *  Nothing opens unless the caret actually sits in a `[[…` — typing
   *  a plain value never summons a popup. `((block))` and `@mention`
   *  are ignored on purpose: a property value naming a block is not a
   *  thing the dialect resolves, and `@` is sugar for a page ref the
   *  `[[` path already covers. */
  async function refreshValueSuggest(field: "edit" | "add", text: string, caret: number) {
    // Bump first: leaving without it lets a search fired for an
    // earlier `[[fo` resolve after the user deleted the brackets and
    // reopen the popup over a field that no longer has a ref context.
    const token = ++valueSearchToken;
    const ctx = detectRefContext(text, caret);
    if (!ctx || ctx.kind !== "page") {
      setValueSuggest(null);
      return;
    }
    try {
      const hits = await searchPages(ctx.query);
      // A newer keystroke already fired: its result is the current one.
      if (token !== valueSearchToken) return;
      setValueSuggest(hits.length > 0 ? { field, hits, index: 0 } : null);
    } catch {
      setValueSuggest(null);
    }
  }

  /** Accept the highlighted page into the field, wrapped as `[[…]]`. */
  function acceptValueSuggest(
    field: "edit" | "add",
    text: string,
    caret: number,
    input: HTMLInputElement | undefined,
  ): boolean {
    const sug = valueSuggest();
    if (!sug || sug.field !== field) return false;
    const ctx = detectRefContext(text, caret);
    if (!ctx || ctx.kind !== "page") return false;
    const hit = sug.hits[sug.index];
    if (!hit) return false;
    const { value, caret: nextCaret } = applySuggestion(text, ctx, hit.title);
    if (field === "edit") setters.setDraft(value);
    else setters.setNewValue(value);
    setValueSuggest(null);
    // Put the caret after the inserted `]]` rather than at the end:
    // a value can hold more than one ref (`related:: [[a]] [[b]]`).
    if (input) {
      queueMicrotask(() => {
        input.setSelectionRange(nextCaret, nextCaret);
        input.focus();
      });
    }
    return true;
  }

  /** Enter or Tab (any modifier, WebKitGTK's Shift+Tab shape included)
   *  accepts the open value suggestion. Returns true when it did, and
   *  only then takes the event. */
  function acceptSuggestOnKey(
    e: KeyboardEvent & { currentTarget: HTMLInputElement },
    field: "edit" | "add",
    input: HTMLInputElement | undefined,
  ): boolean {
    if (e.key !== "Enter" && !isTabKey(e)) return false;
    const el = e.currentTarget;
    const caret = el.selectionStart ?? el.value.length;
    if (!acceptValueSuggest(field, el.value, caret, input)) return false;
    e.preventDefault();
    e.stopPropagation();
    return true;
  }

  return {
    valueSuggest,
    setValueSuggest,
    refreshValueSuggest,
    acceptValueSuggest,
    acceptSuggestOnKey,
  };
}
