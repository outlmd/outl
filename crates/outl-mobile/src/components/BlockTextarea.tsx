import { onCleanup, onMount } from "solid-js";
import {
  autoClosePair,
  autoDeletePair,
  autoPairBracket,
  wrapSelectionWithTyped,
} from "@outl/shared/autocomplete";
import {
  type CaretExit,
  caretExit,
  caretNavKey,
} from "@outl/shared/caret-nav";
import { detectFence } from "@outl/shared/highlight";
import {
  choosePasteRoute,
  linkOverSelection,
  utf16OffsetToCharOffset,
} from "@outl/shared/paste";
import { onTextScaleChange } from "../lib/text-scale";
import { parkCaret, spliceText } from "../lib/textarea";

/**
 * Edit mode for one block: the textarea and nothing else.
 *
 * Everything in here is about surviving the iOS soft keyboard —
 * `beforeinput` instead of `keydown` because WKWebView does not emit
 * reliable per-character key events, and `parkCaret` twice around every
 * programmatic `value =` because WKWebView resets the caret to the end.
 * That is why it is its own file: the rules are about the platform's
 * text input, not about what an outline row looks like.
 */
export function EditableTextarea(props: {
  value: string;
  onInput: (v: string) => void;
  onBlur: () => void;
  onMount?: (el: HTMLTextAreaElement) => void;
  /**
   * Called when the user pastes outline-shaped markdown. Receives
   * the caret position (in chars) and the verbatim clipboard text.
   * The parent is responsible for `preventDefault` semantics on the
   * paste event — we already do that here when this is set.
   */
  onPaste?: (caret: number, text: string) => void;
  /** See `BlockBody`'s doc — fires on Backspace when the textarea is
   *  already empty, instead of the pair-collapse logic below. */
  onDeleteEmpty?: () => void;
  /**
   * An arrow key walked the caret off the edge of this block, with a
   * hardware keyboard (an iPad or an Android phone with one attached;
   * a soft keyboard has no arrows to press).
   *
   * Returns whether the step was taken: `false` is the outline's edge,
   * where the keystroke goes back to the webview so the caret still
   * moves inside the block. The parent must answer **synchronously**,
   * because `preventDefault` only counts during the dispatch — see
   * `@outl/shared/caret-nav`.
   */
  onCaretExit?: (exit: CaretExit) => boolean;
}) {
  let ref!: HTMLTextAreaElement;
  let resizeRaf = 0;

  // Reading `ref.scrollHeight` after writing `ref.style.height` forces
  // a synchronous layout. Doing that on every keystroke makes typing
  // feel sluggish on long pages — coalescing into a single
  // requestAnimationFrame keeps the work to once per frame.
  function autoResize() {
    if (!ref) return;
    if (resizeRaf) return;
    resizeRaf = window.requestAnimationFrame(() => {
      resizeRaf = 0;
      if (!ref) return;
      ref.style.height = "auto";
      ref.style.height = `${ref.scrollHeight}px`;
    });
  }

  // A system text-size change re-sizes the text but not the pixel
  // height set above, so the box re-measures without a remount.
  const offTextScale = onTextScaleChange(autoResize);

  onCleanup(() => {
    offTextScale();
    if (resizeRaf) window.cancelAnimationFrame(resizeRaf);
  });

  onMount(() => {
    autoResize();
    ref.focus();
    // End of the text: a tap into a block means "type here". A
    // cross-block arrow step wants a specific offset instead, and
    // `onMount` is where it gets it — the parent owns that caret (it is
    // what resolved the landing) and re-places it with `parkCaret`,
    // which survives the Solid `value=` re-binding this raw
    // `setSelectionRange` would lose on iOS.
    const len = ref.value.length;
    ref.setSelectionRange(len, len);
    props.onMount?.(ref);
  });

  return (
    <textarea
      ref={ref}
      class="block w-full resize-none border-0 bg-transparent p-0 text-body leading-(--outl-block-leading) outline-none"
      rows="1"
      value={props.value}
      // Keep iOS QuickType (word prediction + autocorrect) ON — it's
      // the suggestion bar the user actually types with. We used to
      // set `autocorrect="off"` (which also hides that bar) purely to
      // stop iOS Smart Punctuation from silently rewriting `--` → `–`,
      // `...` → `…`, `"foo"` → `“foo”` — disastrous for a markdown
      // outliner where code and CLI snippets are syntax-sensitive.
      // That substitution is now killed natively and precisely in
      // `OutlSwizzle` (smartQuotes/smartDashes/smartInsertDelete forced
      // to `.no` on the private WKContentView), so we get the
      // prediction bar back without the punctuation corruption.
      // `autocapitalize` stays off so typing `const` isn't title-cased
      // to `Const`.
      autocapitalize="off"
      // Return makes a new block, so the key says "return", never "go".
      enterkeyhint="enter"
      onKeyDown={(e) => {
        // An arrow at the edge of the block walks into the neighbour
        // without leaving Insert, the way the TUI and the desktop do.
        // Unlike every other handler in this file, this one is a
        // `keydown`: it only ever fires from a hardware keyboard, which
        // does emit reliable key events — the iOS soft keyboard the
        // `beforeinput` rules below exist for has no arrow keys at all.
        // `caretNavKey` reads a modified arrow as a different chord, so
        // only the bare key walks. Mobile has no handler for the modified
        // one (a move is the long-press menu or the range toolbar).
        const navKey = caretNavKey(e);
        if (navKey) {
          if (!props.onCaretExit) return;
          const el = e.currentTarget;
          const exit = caretExit(
            navKey,
            el.value,
            utf16OffsetToCharOffset(el.value, el.selectionStart ?? 0),
            utf16OffsetToCharOffset(el.value, el.selectionEnd ?? 0),
          );
          if (!exit) return; // the caret still has room inside this block
          // Only swallow the key once the parent confirms it took the
          // step: at the outline's edge the webview's own motion is
          // still the right answer.
          if (props.onCaretExit(exit)) e.preventDefault();
          return;
        }
        if (e.key !== "Backspace") return;
        const ta = e.currentTarget;
        // Backspace on an already-empty block deletes the block
        // itself (`DeleteEmptyBlock`, RFC 0254 phase 4b) — mirrors the
        // desktop's `draft().length === 0` check. Checked first: an
        // empty textarea has no pair to collapse, so this and the
        // pair-collapse branch below never both apply.
        if (ta.value.length === 0 && props.onDeleteEmpty) {
          e.preventDefault();
          props.onDeleteEmpty();
          return;
        }
        // Backspace inside an empty `[[]]` or `(())` deletes the
        // whole pair so the user doesn't have to mash four times.
        // We do this in keydown (not input) so we can `preventDefault`
        // before the browser eats the lone `[` to the left of caret.
        if (ta.selectionStart !== ta.selectionEnd) return; // user is deleting a selection
        const caret = ta.selectionStart ?? 0;
        const completion = autoDeletePair(ta.value, caret);
        if (!completion) return;
        e.preventDefault();
        // `ta.value = …` resets the caret to the end of the text in
        // iOS WKWebView. `parkCaret` (called twice — once before and
        // once after `props.onInput` triggers Solid's `value=`
        // re-binding) keeps the caret where we asked.
        ta.value = completion.value;
        parkCaret(ta, completion.caret);
        props.onInput(completion.value);
        parkCaret(ta, completion.caret);
        autoResize();
      }}
      onBeforeInput={(e) => {
        // A Markdown delimiter over a selection wraps it. Otherwise
        // auto-pair `(` / `[` / `{` and step over auto-inserted
        // closers (issue #21) — same Insert-mode behaviour as the
        // TUI. `beforeinput` (not keydown) because iOS soft
        // keyboards don't emit reliable per-character key events;
        // `insertText` with a single-char `data` is the one signal
        // that survives every input method.
        if (e.inputType !== "insertText" || e.isComposing) return;
        const ta = e.currentTarget;
        const start = ta.selectionStart ?? 0;
        const end = ta.selectionEnd ?? start;
        let next: { value: string; start: number; end: number };
        if (start !== end) {
          const typed = e.data ?? "";
          const wrapped = wrapSelectionWithTyped(ta.value, start, end, typed);
          if (!wrapped) return; // typing over a selection
          next = wrapped;
        } else {
          const pair = autoPairBracket(ta.value, start, e.data ?? "");
          if (!pair) return;
          next = { value: pair.value, start: pair.caret, end: pair.caret };
        }
        e.preventDefault();
        // Same caret-reset trap as Backspace above — park twice,
        // around the Solid `value=` re-binding.
        ta.value = next.value;
        parkCaret(ta, next.start, next.end);
        props.onInput(next.value);
        parkCaret(ta, next.start, next.end);
        autoResize();
      }}
      onInput={(e) => {
        const ta = e.currentTarget;
        // Pair completion sits out an IME composition (issue #399).
        // Mid-composition WebKit reports `selectionStart` at the start
        // of the marked run, so `[[` plus the pinyin reads as an
        // unclosed ref, and writing a closer back commits that run as
        // plain text — the keyboard then restarts a composition at the
        // parked caret, once per keystroke. Only a *different* string
        // does that, which is why the draft re-binding is harmless on
        // every other keystroke. The event that ends a composition
        // counts too: some WebKit builds report it with `isComposing`
        // already false, caret still at the start. Nothing is lost by
        // sitting out, since `autoPairBracket` closed the pair on the
        // keystroke itself (the desktop never calls this at all).
        const composing =
          e.isComposing || e.inputType === "insertCompositionText";
        const caret = ta.selectionStart ?? ta.value.length;
        const completion = composing ? null : autoClosePair(ta.value, caret);
        if (completion) {
          // Same caret-reset trap as Backspace above. The user just
          // typed the second `[` (or `(`) and we appended the
          // matching closer; without parkCaret the cursor lands at
          // the end (`[[]]_`) instead of the middle (`[[_]]`).
          ta.value = completion.value;
          parkCaret(ta, completion.caret);
          props.onInput(completion.value);
          parkCaret(ta, completion.caret);
        } else {
          props.onInput(ta.value);
        }
        autoResize();
      }}
      onPaste={(e) => {
        // External-clipboard paste. Routes, in order:
        // 1. fenced code block: native splice, literal.
        // 2. URL over a selection: `[selection](url)`, applied here
        //    (`linkOverSelection`, mirror of `outl_md::link_paste`). It runs
        //    before the `onPaste` guard so a client with no paste callback
        //    (backlink rows) links too, and before `choosePasteRoute` so a
        //    link copied as `<a href>` HTML does not take the rich route.
        // 3. `choosePasteRoute` (shared with desktop): rich (text/html →
        //    markdown so a Slack/Docs/Notion paste keeps its **bold** +
        //    lists), structured (outline / multi-paragraph the backend
        //    splits), or native (a trivial word / URL stays on the browser
        //    splice).
        const ta = e.currentTarget;
        // Inside a fenced code block the whole block is one raw ```lang…```
        // string. Converting a multi-line / outline clipboard would split
        // the fence into sibling blocks and strand the closing ``` on its
        // own line. Let the browser splice the text in literally (newlines
        // preserved), exactly like typing it — `onInput` keeps the draft
        // in sync. (Mirror of the desktop BlockRow guard.)
        if (detectFence(ta.value)) return;
        const start = ta.selectionStart ?? 0;
        const end = ta.selectionEnd ?? start;
        if (start !== end) {
          const link = linkOverSelection(
            ta.value.slice(0, start),
            ta.value.slice(start, end),
            ta.value.slice(end),
            e.clipboardData?.getData("text/plain") ?? "",
          );
          if (link !== null) {
            e.preventDefault();
            const caret = start + link.length;
            spliceText(ta, start, end, link);
            parkCaret(ta, caret);
            props.onInput(ta.value);
            parkCaret(ta, caret);
            autoResize();
            return;
          }
        }
        if (!props.onPaste) return;
        const decision = choosePasteRoute(
          e.clipboardData?.getData("text/html") ?? "",
          e.clipboardData?.getData("text/plain") ?? "",
        );
        if (decision.route === "native") return;
        e.preventDefault();
        // `selectionStart` is a UTF-16 code unit offset; the Rust
        // backend wants a codepoint count. Conversion is a no-op
        // for BMP text but matters when the host block contains
        // emoji or other supplementary-plane characters.
        const caret = utf16OffsetToCharOffset(ta.value, ta.selectionStart ?? 0);
        props.onPaste(caret, decision.text);
      }}
      onBlur={props.onBlur}
    />
  );
}
