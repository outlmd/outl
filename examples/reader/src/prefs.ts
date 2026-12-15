/**
 * Reader preferences: theme, text size and column width. Device-local, kept
 * in `ctx.storage` (never in the op log, never synced), so a phone can read
 * bigger than a desktop.
 *
 * A view function is synchronous and the host's storage read answers
 * synchronously too, so `readPrefs` can run inside a view. It never throws:
 * a missing store, a corrupt value or a host without storage gives defaults.
 */

import type { PluginContext } from "@outl/plugin-sdk";

export const THEMES = ["auto", "light", "dark", "sepia"] as const;
export type Theme = (typeof THEMES)[number];

export interface Prefs {
  theme: Theme;
  /** Body text size in px. */
  size: number;
  /** Column width in `ch`. */
  width: number;
}

export const DEFAULT_PREFS: Prefs = { theme: "auto", size: 19, width: 66 };
export const SIZE_RANGE = { min: 14, max: 30 } as const;
export const WIDTH_RANGE = { min: 44, max: 90 } as const;
const KEY = "prefs";

function clampInt(v: unknown, min: number, max: number, fallback: number): number {
  const n = typeof v === "number" ? v : Number.NaN;
  return Number.isInteger(n) ? Math.min(max, Math.max(min, n)) : fallback;
}

/** Validate untrusted input (storage contents or bridge args). Unknown fields are dropped. */
export function normalizePrefs(raw: unknown, base: Prefs = DEFAULT_PREFS): Prefs {
  const o = raw !== null && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  return {
    theme: (THEMES as readonly unknown[]).includes(o.theme) ? (o.theme as Theme) : base.theme,
    size: clampInt(o.size, SIZE_RANGE.min, SIZE_RANGE.max, base.size),
    width: clampInt(o.width, WIDTH_RANGE.min, WIDTH_RANGE.max, base.width),
  };
}

export function readPrefs(ctx: Pick<PluginContext, "storage">): Prefs {
  try {
    const v: unknown = ctx.storage.get(KEY);
    // A thenable would mean an async host: not readable from a sync view.
    if (v !== null && typeof v === "object" && typeof (v as { then?: unknown }).then === "function") {
      return DEFAULT_PREFS;
    }
    return normalizePrefs(v);
  } catch {
    return DEFAULT_PREFS;
  }
}

export function writePrefs(ctx: Pick<PluginContext, "storage">, p: Prefs): void {
  void ctx.storage.set(KEY, p);
}
