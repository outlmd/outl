import { Show, createSignal, onCleanup, onMount } from "solid-js";

import { getThemeConfig, workspaceStats } from "@outl/shared/api/commands";
import { bootMark } from "@outl/shared/boot";
import { setDiagramsMode } from "@outl/shared/diagram";
import { setJournalTitleFormat } from "@outl/shared/journal";
import { CrashReportsNotice } from "@outl/shared/polish";
import { installTheme } from "@outl/shared/theme";

import { getEditorDiagrams } from "./lib/api";
import { dismissBootSplash } from "./lib/splash";

import { Journal } from "./components/Journal";
import { Onboarding } from "./components/Onboarding";

/** `localStorage` key for the first-run flag (pure UI state — never an Op). */
const ONBOARDED_KEY = "outl.onboarded";

/**
 * Whether the user has completed (or skipped) first-run onboarding.
 *
 * This is a per-install UI flag, not workspace state, so it lives in
 * `localStorage` and deliberately does NOT go through the op log — it
 * must not converge across devices (each device onboards once).
 *
 * Mobile has no "is a workspace chosen?" backend gate (a fresh install
 * always resolves *a* root — the local default), so the first-run flag
 * is the only signal that distinguishes a brand-new install from a
 * returning one.
 */
function hasOnboarded(): boolean {
  try {
    return localStorage.getItem(ONBOARDED_KEY) === "1";
  } catch {
    return false;
  }
}

function markOnboarded() {
  try {
    localStorage.setItem(ONBOARDED_KEY, "1");
  } catch {
    // Private mode / disabled storage — onboarding re-shows next launch.
    // Harmless, never blocks the app.
  }
}

function App() {
  const [onboarded, setOnboarded] = createSignal(hasOnboarded());

  function finishOnboarding() {
    markOnboarded();
    setOnboarded(true);
  }

  onMount(async () => {
    // First run has no journal to wait for, so nothing on the Journal
    // path will dismiss the splash. Onboarding *is* the first screen
    // here, so it dismisses on mount — otherwise a brand-new install
    // sat behind the logo until the 4s failsafe, which is the exact
    // floor the timer-dismissed splash was removed to delete.
    if (!onboarded()) dismissBootSplash();
    // Hydrate the theme BEFORE the rest of the boot routine so the
    // first painted frame already uses the real palette instead of
    // the static `styles.css` boot values (mirrors the desktop's
    // `App.tsx` — see its `hydrateTheme` comment).
    //
    // `get_theme_config` reads `outl_config::ThemeCfg` on the Rust
    // side and resolves `preset_dark` for us — never empty, even for
    // a config that only ever set `preset` (RFC 0022's
    // backwards-compatibility guarantee). If the read fails (no
    // config file yet, backend not up), fall back to the brand pair
    // `outl-light` / `outl` — the two presets must actually differ,
    // or `mode: "auto"` has nothing to switch between and OS-light
    // users get the dark palette every time
    // (`outl-theme::presets::outl()` is dark).
    let cfg: { mode: "light" | "dark" | "auto"; preset: string; presetDark: string };
    try {
      const themeConfig = await getThemeConfig();
      cfg = {
        mode: themeConfig.mode,
        preset: themeConfig.preset,
        presetDark: themeConfig.preset_dark,
      };
    } catch {
      cfg = { mode: "auto", preset: "outl-light", presetDark: "outl" };
    }
    try {
      const unsubscribe = await installTheme(cfg);
      onCleanup(unsubscribe);
      // The palette is on `<html>`. Reported even though the inline
      // `<head>` script usually painted the same colours already — the
      // mark measures when the *authoritative* palette landed, and the
      // gap between the two is exactly what the cache is hiding from the
      // user.
      bootMark("theme_applied");
    } catch {
      // No backend at all (shouldn't happen). Keep the static boot frame.
    }
    try {
      setDiagramsMode(await getEditorDiagrams());
    } catch {
      // No config yet. The default is Pele.
    }
    try {
      // Reactive: a late value only re-renders the labels, it blocks nothing.
      setJournalTitleFormat((await workspaceStats()).journal_title_format);
    } catch {
      // No backend yet. Journal dates keep their default display.
    }
  });

  return (
    <div class="flex h-full flex-col bg-(--color-outl-bg)">
      <Show
        when={onboarded()}
        fallback={<Onboarding onFinish={finishOnboarding} />}
      >
        <Journal />
        {/* After onboarding, never during it: the flow already owns the
         *  screen, and a disclosure stacked on it is one more thing to
         *  get past. `fixed`, so it is not a row in this flex column
         *  (RFC 0377 section 6). */}
        <CrashReportsNotice />
      </Show>
    </div>
  );
}

export default App;
