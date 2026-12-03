/**
 * Keys the embedded browser would answer, kept away from it.
 *
 * WebView2 reloads on `F5` / `Ctrl+R` from inside a textarea and loses the
 * draft, prints on `Ctrl+P`, opens devtools on `F12`, walks its own history
 * on `Alt+←` and the mouse back button. None of those is ever the processor
 * of a key in outl, so a capture-phase listener calls `preventDefault` on
 * them before anything else runs. The release build on Windows also turns
 * the accelerators off at the source (`webview_boot.rs`); this is the half
 * that covers every platform and the dev build.
 *
 * It **never** calls `stopPropagation`: the catalog dispatcher
 * (`installShortcuts`) still sees the key and still runs its chord or shows
 * the nudge. No `Action` exists for these keys, which is why this sits
 * outside the per-client verdicts of invariant 12. That no row takes a key
 * away from a catalog binding is pinned against the real catalog by
 * `src-tauri/tests/browser_guard.rs`, which reads the same table.
 */
import type { Chord } from "./api";
import table from "./browser-guard.chords.json";
import { eventToChord } from "./shortcuts";

export interface GuardedChord {
  chord: Chord;
  /** What the browser would do with it. */
  why: string;
  /** Released in a dev build, so the inspector stays reachable. */
  devtools?: boolean;
  /** A text field keeps it (`Option+←` moves by word on macOS). */
  outsideFields?: boolean;
}

export const GUARDED: readonly GuardedChord[] = table as GuardedChord[];

function sameChord(a: Chord, b: Chord): boolean {
  if (a.mods !== b.mods || a.key.kind !== b.key.kind) return false;
  return !("value" in a.key) || a.key.value === (b.key as typeof a.key).value;
}

function isTextField(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLInputElement ||
    (target instanceof HTMLElement && target.isContentEditable)
  );
}

/** Mouse back / forward. Navigation itself is `installMouseNav`'s. */
const HISTORY_BUTTONS = new Set([3, 4]);

/**
 * Install the guard on `window` in the capture phase. Returns the cleanup.
 * `dev` releases the devtools rows; the app passes `import.meta.env.DEV`.
 */
export function installBrowserGuard(opts: { dev: boolean }): () => void {
  const rows = GUARDED.filter((r) => !(opts.dev && r.devtools));

  const onKey = (e: KeyboardEvent) => {
    const chord = eventToChord(e);
    if (!chord) return;
    const row = rows.find((r) => sameChord(r.chord, chord));
    if (!row) return;
    if (row.outsideFields && isTextField(e.target)) return;
    e.preventDefault();
  };
  const onAux = (e: MouseEvent) => {
    if (HISTORY_BUTTONS.has(e.button)) e.preventDefault();
  };

  window.addEventListener("keydown", onKey, { capture: true });
  window.addEventListener("auxclick", onAux, { capture: true });
  return () => {
    window.removeEventListener("keydown", onKey, { capture: true });
    window.removeEventListener("auxclick", onAux, { capture: true });
  };
}
