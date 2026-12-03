/**
 * The system text size (iOS Dynamic Type, Android font scale) as a ratio
 * every type token multiplies by.
 *
 * **Why the native shell measures it.** A webview ignores the setting: the
 * page renders at its own pixel sizes no matter what the user chose in
 * Settings. So `OutlTextScale.swift` computes
 * `UIFontMetrics(forTextStyle: .body).scaledValue(for: 17) / 17` and
 * `OutlTextScale.kt` `applyDimension(SP, 17) / applyDimension(DIP, 17)`
 * (which already carries Android 14's non-linear curve), and both push
 * `{"scale": n}` through the `TextScale` bridge (`lib/native-bridge.ts`).
 *
 * This module writes two properties on `:root`:
 *
 * - `--outl-type-scale`: the content, clamped to `0.82..2.0`. Past 2.0 a
 *   block's row no longer fits a phone's width; below 0.82 is under iOS's
 *   own xSmall.
 * - `--outl-chrome-scale`: the same value capped at 1.3. The bottom bar,
 *   the journal header, the week strip and the sheet headers have a fixed
 *   number of controls in a fixed width, so they grow less, the way UIKit
 *   bars do. `.outl-chrome-type` (`styles.css`) points the tokens at it.
 *
 * `styles.css` defaults both to 1, so a browser or a native side that never
 * reports renders exactly the design sizes.
 *
 * **The first frame is only right on Android**, which hands the value over
 * synchronously. iOS posts back through `evaluateJavaScript` after the
 * page asks, so a non-default size paints once at 1 and then reflows.
 * Closing that needs the value injected at document start (a
 * `WKUserScript` setting `window.__outlTextScale`), which `native-bridge`
 * already reads at install.
 */

import { installNativeBridge, type NativeBridgeGlobals } from "./native-bridge";

/** Floor for the content: iOS xSmall (14pt body over 17) rounds to 0.824. */
export const CONTENT_MIN = 0.82;
/** Ceiling for the content. */
export const CONTENT_MAX = 2;
/** Ceiling for the chrome. */
export const CHROME_MAX = 1.3;

export type TextScaleGlobals = NativeBridgeGlobals<"TextScale">;

const TYPE = "--outl-type-scale";
const CHROME = "--outl-chrome-scale";

/**
 * Reads a native payload (`{scale}`, its JSON string, or a bare number)
 * into a positive finite ratio rounded to three places. Anything else is
 * `undefined`, which clears the properties so the 1.0 default applies
 * instead of a bogus size.
 */
export function parseTextScale(raw: unknown): number | undefined {
  let value = raw;
  if (typeof value === "string") {
    try {
      value = JSON.parse(value);
    } catch {
      return undefined;
    }
  }
  if (typeof value === "object" && value !== null && !Array.isArray(value)) {
    value = (value as Record<string, unknown>).scale;
  }
  if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) {
    return undefined;
  }
  return Math.round(value * 1000) / 1000;
}

const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));

const listeners = new Set<() => void>();

/**
 * Calls `fn` after the effective content scale changes. A box sized in
 * pixels from its own text (the editing textarea's `style.height`) does
 * not follow a font-size change on its own, so it re-measures here.
 * Returns the unsubscribe.
 */
export function onTextScaleChange(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

/** Writes the clamped content and chrome ratios onto `root`, or clears both. */
export function applyTextScale(
  scale: number | undefined,
  root: HTMLElement = document.documentElement,
): void {
  const before = root.style.getPropertyValue(TYPE);
  if (scale === undefined) {
    root.style.removeProperty(TYPE);
    root.style.removeProperty(CHROME);
  } else {
    const content = clamp(scale, CONTENT_MIN, CONTENT_MAX);
    root.style.setProperty(TYPE, String(content));
    root.style.setProperty(CHROME, String(Math.min(content, CHROME_MAX)));
  }
  if (root.style.getPropertyValue(TYPE) === before) return;
  for (const fn of listeners) fn();
}

/** Wires the `TextScale` bridge once, at app boot, before the first render. */
export function installTextScale(
  win: Window = window,
  root: HTMLElement = win.document.documentElement,
): void {
  installNativeBridge("TextScale", (raw) => applyTextScale(parseTextScale(raw), root), win);
}
