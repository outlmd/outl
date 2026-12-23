import {
  autoPairBracket,
  wrapSelectionWithTyped,
} from "@outl/shared/autocomplete";

export interface BlockBeforeInputDeps {
  textarea: () => HTMLTextAreaElement | undefined;
  setText: (value: string) => void;
  /** Recompute the suggestion popup. */
  refresh: () => void;
}

/**
 * The block editor's `beforeinput` handler.
 *
 * With a selection, typing a Markdown delimiter wraps it. Without one,
 * auto-pair `(` / `[` / `{` and step over auto-inserted closers
 * (issue #21) — same Insert-mode behaviour as the TUI. Typing the
 * second `[` lands as `[[|]]`, so the `[[` ref flow keeps working
 * without `autoClosePair` (the closer is never doubled).
 * `beforeinput` (not keydown) so layouts that reach brackets via
 * AltGr / Option dead keys are matched by the character actually
 * produced, never by the physical key.
 */
export function createBlockBeforeInput(deps: BlockBeforeInputDeps) {
  return (e: InputEvent) => {
    if (e.inputType !== "insertText" || e.isComposing) return;
    const ta = deps.textarea();
    if (!ta) return;
    const start = ta.selectionStart ?? 0;
    const end = ta.selectionEnd ?? start;
    let next: { value: string; start: number; end: number };
    if (start !== end) {
      const wrapped = wrapSelectionWithTyped(ta.value, start, end, e.data ?? "");
      if (!wrapped) return; // typing over a selection
      next = wrapped;
    } else {
      const pair = autoPairBracket(ta.value, start, e.data ?? "");
      if (!pair) return;
      next = { value: pair.value, start: pair.caret, end: pair.caret };
    }
    e.preventDefault();
    deps.setText(next.value);
    ta.value = next.value;
    ta.setSelectionRange(next.start, next.end);
    // Setting the value programmatically doesn't fire `onInput`, and
    // the caret may now sit inside a `[[…]]` — refresh the suggester.
    deps.refresh();
  };
}
