/* @refresh reload */
import { render } from "solid-js/web";
import { attachConsole } from "@tauri-apps/plugin-log";
import { bootMark } from "@outl/shared/boot";
import App from "./App";
import { installSafeArea } from "./lib/safe-area";
import { installTextScale } from "./lib/text-scale";
import { installDocumentScrollLock } from "./lib/document-scroll-lock";
import { installNativeTouch } from "./lib/native-touch";
import { installPinchSpread } from "./lib/pinch-spread";
import { installNativeContextMenu } from "./lib/native-menu";
import "./styles.css";

// The earliest point a module can report. Everything before this is the
// document and the inline palette script; everything after is the app.
// Reported here rather than in `App`'s `onMount` so the number brackets
// Solid's own mount cost instead of hiding it.
bootMark("html_parsed");

// Before the first render, so the first painted frame already sits below the
// status bar. The native shell supplies the real insets; see `lib/safe-area.ts`.
installSafeArea();
// Before the first render too, but only Android reads the size
// synchronously (`window.OutlTextScale.get()`). iOS answers the
// `outlTextScale` message one round-trip later, so its first frame is the
// design size and reflows once. See `lib/text-scale.ts`.
installTextScale();
// The shell is not a page: the WKWebView must not be left holding a
// document scroll, or the journal header sits under the status bar for
// the rest of the session. See `lib/document-scroll-lock.ts`.
installDocumentScrollLock();
// The system callout loses to the app's own long-press everywhere but a
// text field, and `:active` press states paint on iOS. See
// `lib/native-touch.ts`.
installNativeTouch(document);
// One two-finger recogniser for every row that folds or expands on a
// pinch; the rows opt in with `data-pinch-target`. Document-level because
// a per-row listener cannot beat the scroller for the second finger. See
// `lib/pinch-spread.ts`.
installPinchSpread(document);
// iOS draws the long-press menu itself and asks the page for its rows.
// Without the handshake (a browser, Android, an older shell) the JS hold
// keeps opening the menu. See `lib/native-menu.ts`.
installNativeContextMenu();

// Forward Rust logs (the `Webview` target of tauri-plugin-log) into the browser
// console, so backend `log::` lines show up in Safari Web Inspector alongside
// the frontend's own `console.*`. Best-effort: outside a Tauri webview it no-ops.
void attachConsole().catch(() => {});

const mount = () => render(() => <App />, document.getElementById("root") as HTMLElement);

// `?mock=1` in `bun run dev` swaps the Tauri backend for an in-memory
// workspace so the UI runs in a plain browser. Dev builds only: the
// branch, and the mock with it, is dropped from production bundles.
if (import.meta.env.DEV && new URLSearchParams(location.search).has("mock")) {
  void import("@outl/shared/mock").then((m) => {
    if (m.wantsMock()) m.installMockBackend();
    mount();
  });
} else {
  mount();
}
