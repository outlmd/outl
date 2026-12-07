import { createSignal } from "solid-js";

import { safeStore, type PrefStore } from "../local-store";

/**
 * Which sections below the outline fold. Global per device, never per page.
 *
 * **Per-device view state, in `localStorage`.** Not `config.toml`
 * (`managed = true` makes `outl_config::save` a no-op, and this is GUI-only
 * state) and not an `Op` (root `CLAUDE.md` invariant 7, `UX.md` section 5:
 * two devices disagreeing about what they have folded is not a conflict to
 * reconcile). Same arrangement as `journal-stream/pref.ts`.
 *
 * Unreadable or unrecognised stored values read as the section's default.
 */
export type FoldableSection = "backlinks" | "nested-pages" | "namespace-mentions";

export const SECTION_FOLD_KEYS: Readonly<Record<FoldableSection, string>> = {
  backlinks: "outl.section-fold.backlinks",
  "nested-pages": "outl.section-fold.nested-pages",
  "namespace-mentions": "outl.section-fold.namespace-mentions",
};

/** `true` = folded. Backlinks open, Nested pages open, Mentions folded (today's behaviour). */
export const SECTION_FOLD_DEFAULTS: Readonly<Record<FoldableSection, boolean>> = {
  backlinks: false,
  "nested-pages": false,
  "namespace-mentions": true,
};

function readOne(section: FoldableSection, store: PrefStore | null): boolean {
  try {
    const raw = store?.getItem(SECTION_FOLD_KEYS[section]);
    if (raw === "true") return true;
    if (raw === "false") return false;
  } catch {
    // Unreadable storage reads as the default.
  }
  return SECTION_FOLD_DEFAULTS[section];
}

export function readSectionFolds(
  store: PrefStore | null = safeStore(),
): Record<FoldableSection, boolean> {
  return {
    backlinks: readOne("backlinks", store),
    "nested-pages": readOne("nested-pages", store),
    "namespace-mentions": readOne("namespace-mentions", store),
  };
}

const [folds, setFolds] = createSignal(readSectionFolds());

/** Whether `section` is folded. Reactive. */
export function sectionFolded(section: FoldableSection): boolean {
  return folds()[section];
}

/** Never throws; `store: null` is memory only (tests). */
export function setSectionFolded(
  section: FoldableSection,
  folded: boolean,
  store: PrefStore | null = safeStore(),
): void {
  setFolds((prev) => ({ ...prev, [section]: folded }));
  try {
    store?.setItem(SECTION_FOLD_KEYS[section], String(folded));
  } catch {
    // A full or locked storage costs persistence, never the fold.
  }
}

/** Flip `section` and return its new state (`true` = folded). */
export function toggleSectionFolded(
  section: FoldableSection,
  store: PrefStore | null = safeStore(),
): boolean {
  const next = !sectionFolded(section);
  setSectionFolded(section, next, store);
  return next;
}
