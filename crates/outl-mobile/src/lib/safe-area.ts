/**
 * The single source of the system safe-area insets for every surface.
 *
 * **Why `env(safe-area-inset-*)` is not enough on its own.** The native
 * shell is edge-to-edge (a full-screen `WKWebView` on iOS,
 * `enableEdgeToEdge()` on Android), so the status bar, notch and
 * navigation bar all sit on top of the page. Neither webview reliably
 * publishes them through `env()`: when the value is missing, a bare
 * `max(env(safe-area-inset-top), 12px)` is an invalid comparison and the
 * whole declaration is dropped, and when it is published as 0 the 12px
 * floor becomes the only padding, which is not a safe area.
 *
 * So the native side measures the insets (iOS `safeAreaInsets`, Android
 * `WindowInsets` system bars + display cutout) and hands them over, in
 * CSS pixels, through the `SafeArea` bridge (`lib/native-bridge.ts`).
 * This module writes them onto `:root` as `--safe-area-inset-*`. The
 * stylesheet declares those same properties with an `env()` fallback
 * (`styles.css`), so a browser, the dev mock, or a platform that never
 * calls in still resolves to whatever `env()` says. Components read the
 * variable, never `env()` directly.
 */

import { installNativeBridge, type NativeBridgeGlobals } from "./native-bridge";

export type SafeAreaInsets = {
  top: number;
  right: number;
  bottom: number;
  left: number;
};

const SIDES = ["top", "right", "bottom", "left"] as const;

/** The custom property carrying one side, e.g. `--safe-area-inset-top`. */
export function safeAreaProperty(side: (typeof SIDES)[number]): string {
  return `--safe-area-inset-${side}`;
}

/** The native bridge as the page sees it (see `lib/native-bridge.ts`). */
export type SafeAreaGlobals = NativeBridgeGlobals<"SafeArea">;

/**
 * Reads a native payload (an object, or the JSON string Android returns)
 * into the sides that are usable: finite and non-negative. A side that is
 * missing or garbage is left out, so its property is cleared and the
 * `env()` fallback applies instead of a bogus value.
 */
export function parseSafeAreaInsets(raw: unknown): Partial<SafeAreaInsets> {
  let value = raw;
  if (typeof value === "string") {
    try {
      value = JSON.parse(value);
    } catch {
      return {};
    }
  }
  if (typeof value !== "object" || value === null) return {};
  const out: Partial<SafeAreaInsets> = {};
  for (const side of SIDES) {
    const n = (value as Record<string, unknown>)[side];
    if (typeof n === "number" && Number.isFinite(n) && n >= 0) {
      out[side] = Math.round(n * 100) / 100;
    }
  }
  return out;
}

/** Writes the insets onto `root`; a side not in `insets` is cleared. */
export function applySafeAreaInsets(
  insets: Partial<SafeAreaInsets>,
  root: HTMLElement = document.documentElement,
): void {
  for (const side of SIDES) {
    const n = insets[side];
    if (n === undefined) root.style.removeProperty(safeAreaProperty(side));
    else root.style.setProperty(safeAreaProperty(side), `${n}px`);
  }
}

/**
 * Wires the bridge once, at app boot, through the shared handshake
 * (`lib/native-bridge.ts`). Native pushes again on every rotation,
 * multitasking resize, display-cutout or system-bar change.
 */
export function installSafeArea(
  win: Window = window,
  root: HTMLElement = win.document.documentElement,
): void {
  installNativeBridge(
    "SafeArea",
    (raw) => applySafeAreaInsets(parseSafeAreaInsets(raw), root),
    win,
  );
}
