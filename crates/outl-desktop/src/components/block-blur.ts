/**
 * Who blurred the block editor: the user, or something outside outl.
 *
 * A blur the user caused ends the edit, as it always has: a click
 * elsewhere blurs inside its own `mousedown`, `Esc` calls `blur()` inside
 * its own `keydown`, and a focus outl moves names where it went
 * (`relatedTarget`).
 *
 * Two blurs are none of those, and leaving the block there lost text:
 *
 * - **Cmd+Tab.** The window loses focus (`document.hasFocus()` false).
 * - **A writing assistant.** Measured with LanguageTool for Desktop on
 *   macOS: picking a suggestion in its card blurs the textarea through
 *   the Accessibility API while the window keeps focus, with no
 *   `relatedTarget` and no click or key in the page. Focus comes back
 *   about 1 ms later and the correction arrives as a typed key, so an
 *   editor that had already unmounted dropped it.
 *
 * Both save the draft and stay in the block. A misread blur would leave
 * an editor open with the keyboard somewhere else, so when the window
 * still has focus and the textarea does not get it back within
 * `REFOCUS_DEADLINE_MS`, the edit ends the way it used to.
 */

/** How long an external blur waits for focus to come back to the block. */
export const REFOCUS_DEADLINE_MS = 1000;

const USER_INPUT = ["pointerdown", "mousedown", "keydown", "pointermove"] as const;

let inputInThisTask = false;
let clockInstalled = false;

/**
 * Mark the task a user input runs in. A blur in the same task is that
 * input's doing; the flag clears on the next macrotask, before an
 * Accessibility-driven blur can arrive in a task of its own.
 */
function installInputClock() {
  if (clockInstalled || typeof window === "undefined") return;
  clockInstalled = true;
  const mark = (e: Event) => {
    // A pointer that moves with no button down blurs nothing.
    if (e.type === "pointermove" && (e as PointerEvent).buttons === 0) return;
    if (inputInThisTask) return;
    inputInThisTask = true;
    setTimeout(() => {
      inputInThisTask = false;
    }, 0);
  };
  for (const type of USER_INPUT) window.addEventListener(type, mark, true);
}

/** Did something outside outl take focus from the block editor? */
export function blurIsExternal(e: FocusEvent): boolean {
  if (!document.hasFocus()) return true;
  if (e.relatedTarget !== null) return false;
  return !inputInThisTask;
}

export interface BlurGuardDeps {
  textarea: () => HTMLTextAreaElement | undefined;
  /** Persist the draft without leaving, or `undefined` when the host cannot. */
  save: () => (() => Promise<void>) | undefined;
  /** Persist and leave the block: the answer to a blur the user caused. */
  commit: () => Promise<void>;
}

export function createBlurGuard(deps: BlurGuardDeps) {
  installInputClock();
  let deadline: ReturnType<typeof setTimeout> | undefined;

  function clear() {
    if (deadline !== undefined) clearTimeout(deadline);
    deadline = undefined;
  }

  function onBlur(e: FocusEvent) {
    clear();
    const save = deps.save();
    if (!save || !blurIsExternal(e)) {
      void deps.commit();
      return;
    }
    void save();
    // Cmd+Tab: the user is in another app, and coming back hands the
    // caret back on its own. Only an in-window blur can strand the editor.
    if (!document.hasFocus()) return;
    deadline = setTimeout(() => {
      deadline = undefined;
      const ta = deps.textarea();
      if (ta?.isConnected && document.activeElement !== ta && document.hasFocus()) {
        void deps.commit();
      }
    }, REFOCUS_DEADLINE_MS);
  }

  return { onBlur, onFocus: clear, dispose: clear };
}
