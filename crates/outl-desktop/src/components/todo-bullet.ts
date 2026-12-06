import type { TodoState } from "@outl/shared/api/types";

/** Bullet glyph + click action: folds the task states and none into
 *  a single visual primitive (TUI parity, `▢` / `▨` / `▣` / `•`). */
export function todoBulletGlyph(t: TodoState | null): string {
  if (t === "DONE") return "▣";
  if (t === "DOING") return "▨";
  if (t === "TODO") return "▢";
  return "•";
}

export function todoBulletClass(t: TodoState | null): string {
  if (t === "DONE") {
    return "text-(--color-outl-todo-done-fg)";
  }
  // DOING shares the open colour: it is unfinished work, and the
  // half-filled glyph already carries the distinction.
  if (t === "TODO" || t === "DOING") {
    return "text-(--color-outl-todo-open-fg)";
  }
  return "text-(--color-outl-fg-dimmer)";
}
