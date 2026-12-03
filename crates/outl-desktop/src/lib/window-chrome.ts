import { isMac } from "./palette-results";

/**
 * Which window the page is drawn into, as `styles.css` needs to know it.
 *
 * On macOS the main window is transparent, its title bar is an overlay
 * and the sidebar material sits behind the page (`tauri.macos.conf.json`).
 * The page has to cooperate: `<html>`, `<body>` and `#root` go transparent
 * so the material shows through the sidebar, and the outline column paints
 * the theme background itself. That is only safe where the material exists,
 * so the CSS keys on `data-window-chrome`, never on a platform guess of its
 * own, and the mark is set from the same two facts that decide the window.
 *
 * `null` is the opaque window Linux and Windows get, and a plain browser on
 * a Mac running `bun run dev`, where a transparent page would show a white
 * tab behind it.
 */
export type WindowChrome = "mac-vibrant" | null;

export const WINDOW_CHROME_ATTR = "data-window-chrome";

export function windowChromeFor(env: { mac: boolean; tauri: boolean }): WindowChrome {
  return env.mac && env.tauri ? "mac-vibrant" : null;
}

function currentEnv(): { mac: boolean; tauri: boolean } {
  return {
    mac: isMac(),
    tauri: typeof window !== "undefined" && "__TAURI_INTERNALS__" in window,
  };
}

/** Resolved once: the window does not change platform while it runs. */
export const windowChrome: WindowChrome = windowChromeFor(currentEnv());

/**
 * Marks `root` with this window's chrome. Idempotent.
 *
 * Runs at module evaluation, after the first HTML frame. That frame is the
 * opaque brand background from `index.html`'s unlayered rule, which is the
 * branded first frame the boot path owes; the material appears the moment
 * the bundle runs.
 */
export function installWindowChrome(
  root: HTMLElement = document.documentElement,
  env: { mac: boolean; tauri: boolean } = currentEnv(),
): void {
  const chrome = windowChromeFor(env);
  if (chrome) root.setAttribute(WINDOW_CHROME_ATTR, chrome);
  else root.removeAttribute(WINDOW_CHROME_ATTR);
}

/**
 * The `data-tauri-drag-region` value for a strip of window chrome.
 *
 * Bare (`""`), never `"deep"`: only a press on the strip element itself
 * drags, so the page title (the rename door) and the buttons inside stay
 * clickable. `undefined` drops the attribute where the OS draws a real
 * title bar, so Linux and Windows keep their behaviour.
 */
export function dragRegion(chrome: WindowChrome = windowChrome): "" | undefined {
  return chrome ? "" : undefined;
}
