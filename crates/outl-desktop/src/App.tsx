import { Show, createSignal, onCleanup, onMount } from "solid-js";

import { getThemeConfig, openTodayJournal } from "@outl/shared/api/commands";
import {
  bootMark,
  onPagePreview,
  PreviewOutline,
  waitWorkspaceReady,
  workspaceOpenFailure,
  type WorkspaceOpenFailure,
} from "@outl/shared/boot";
import type { PageView } from "@outl/shared/api/types";
import { setDiagramsMode } from "@outl/shared/diagram";
import { setJournalTitleFormat } from "@outl/shared/journal";
import { configureSectionFold, foldReadTicket } from "@outl/shared/section-fold";
import { installTheme } from "@outl/shared/theme";

import {
  currentWorkspace,
  getSettings,
  retryWorkspaceOpen,
  workspaceStats,
} from "./lib/api";
import { onMenuImport, onWorkspaceReady } from "./lib/events";
import { closeImport, importOpen, openImport, openImportedWorkspace } from "./lib/import";
import { applyPageState, armBootFoldHydration } from "./lib/page-view";
import { appState, setAppState } from "./lib/store";
import { switchWorkspace } from "./lib/switch-workspace";
import { AppShell } from "./components/AppShell";
import { ImportModal } from "./components/ImportModal";
import { Onboarding } from "./components/Onboarding";
import { WorkspaceOpenFailed } from "./components/WorkspaceOpenFailed";

/** `localStorage` key for the first-run flag (pure UI state — never an Op). */
const ONBOARDED_KEY = "outl.onboarded";

/**
 * Whether the user has completed (or skipped) first-run onboarding.
 *
 * This is a per-install UI flag, not workspace state, so it lives in
 * `localStorage` and deliberately does NOT go through the op log — it
 * must not converge across devices (each device onboards once). A
 * returning user whose workspace already opens at boot is treated as
 * onboarded so we never re-show the flow.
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
    // Private mode / disabled storage — onboarding just re-shows next
    // launch. Harmless, never blocks the app.
  }
}

/**
 * Root component.
 *
 * Three states, decided in order:
 *
 *   - workspace already open (returning user) → `<AppShell />`.
 *   - never onboarded → `<Onboarding />` (pick storage, optional pairing).
 *   - onboarded but no workspace open (e.g. picked folder removed) →
 *     fall back into `<Onboarding />` so the user re-picks.
 *
 * The split is intentional: the user can re-pick a workspace at runtime
 * (File → Switch Workspace…, see `lib/switch-workspace.ts`) without remounting the
 * whole app.
 */
function App() {
  const [ready, setReady] = createSignal(false);
  const [checked, setChecked] = createSignal(false);
  const [onboarded, setOnboarded] = createSignal(hasOnboarded());
  // Whether a workspace is already configured (`settings.last_workspace`).
  // Distinct from `ready` (the workspace has finished materializing): during
  // boot the config is known instantly but the background opener is still
  // replaying the op log, so `hasConfig && !ready` is the "opening" state — it
  // must render a loading screen, NOT the workspace picker. Showing the picker
  // there makes a returning user think their config was lost.
  const [hasConfig, setHasConfig] = createSignal(false);
  // Today's journal, read off disk before the workspace opened. Painted
  // in place of the spinner; replaced wholesale by `<AppShell />` the
  // moment the workspace is ready. Never editable — see
  // `@outl/shared/boot`'s `onPagePreview`.
  const [preview, setPreview] = createSignal<PageView | null>(null);
  // Why the boot open failed, when it did. Wins over the preview and the
  // spinner: an open that failed is not "still opening", and waiting on
  // it is the endless "Opening your workspace…" of #717.
  const [openFailure, setOpenFailure] = createSignal<WorkspaceOpenFailure | null>(
    null,
  );
  // A retry or a re-pick is in flight; the failure screen disables itself.
  const [recovering, setRecovering] = createSignal(false);
  // Why the folder picked through "Choose another folder" did not open.
  // Kept apart from `openFailure`: it is about a different folder.
  const [pickError, setPickError] = createSignal<string | null>(null);

  function finishOnboarding() {
    markOnboarded();
    setOnboarded(true);
  }

  async function refresh() {
    try {
      const ws = await currentWorkspace();
      if (ws) {
        const stats = await workspaceStats();
        setAppState("workspace", stats);
        setJournalTitleFormat(stats.journal_title_format);
        setReady(stats.ready);
        // A returning user whose workspace already opens has, by
        // definition, set up before — never re-show onboarding for them.
        if (stats.ready && !onboarded()) finishOnboarding();
        setOpenFailure(null);
      } else {
        setReady(false);
        // A backend built before the command existed rejects: no failure.
        setOpenFailure(await workspaceOpenFailure().catch(() => null));
      }
    } finally {
      setChecked(true);
    }
  }

  /** "Try again": open the same folder, synchronously, so the real error comes back. */
  async function retryOpen(failure: WorkspaceOpenFailure) {
    setRecovering(true);
    setPickError(null);
    try {
      await retryWorkspaceOpen(failure.path);
      await refresh();
    } catch (e) {
      setOpenFailure({
        path: failure.path,
        reason: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setRecovering(false);
    }
  }

  /** "Choose another folder": the same dialog and switch as File → Switch Workspace…. */
  async function chooseAnother() {
    setRecovering(true);
    setPickError(null);
    try {
      // `set_workspace`'s error names the folder it tried, so it reads
      // on its own under the original failure.
      await switchWorkspace({ setError: setPickError, reload: refresh });
    } finally {
      setRecovering(false);
    }
  }

  /**
   * Pull `[theme]` (RFC 0022's light/dark pair) via `get_theme_config`
   * and install it as CSS custom properties on `<html>` + `<body>`,
   * following `prefers-color-scheme` when `mode = "auto"`. Falls back
   * to the built-in `outl-light` / `outl` pair when settings/config
   * aren't readable yet — the default `_root_` CSS already paints the
   * brand background, so a delayed palette load just upgrades the
   * colors. Returns the `installTheme` unsubscribe so the caller can
   * tear down the media-query listener.
   */
  async function hydrateTheme(): Promise<() => void> {
    try {
      const s = await getSettings();
      // A configured workspace is known from `settings.last_workspace` on disk
      // IMMEDIATELY — long before the background opener publishes the live
      // `storage_root` (that only happens after the op-log replay). This is the
      // signal the gate uses to show "opening…" instead of the picker, so read
      // it here, in the earliest boot step. `null` (or unreadable settings on a
      // true first run) leaves it false → the picker, correctly.
      setHasConfig(s.last_workspace != null);
      // The backlinks direction is not read here: it is the workspace's
      // synced value (RFC 0683) and arrives with the first backlinks reply.
      // `s.backlinks_order` is only the config default for a workspace
      // that never set one, which the backend resolves itself.
      setDiagramsMode(s.diagrams);
      const cfg = await getThemeConfig();
      const unsubscribe = await installTheme({
        mode: cfg.mode,
        preset: cfg.preset,
        presetDark: cfg.preset_dark,
      });
      // The authoritative palette is on `<html>`. The inline `<head>`
      // script usually painted the same colours already; the gap between
      // the two marks is exactly what that cache hides from the user.
      bootMark("theme_applied");
      return unsubscribe;
    } catch {
      // First boot before the workspace lock is created — install the
      // built-in default pair explicitly so we still ship the brand
      // colors. A total backend failure keeps the static boot frame.
      try {
        return await installTheme({
          mode: "auto",
          preset: "outl-light",
          presetDark: "outl",
        });
      } catch {
        // No backend at all (shouldn't happen) — keep the static
        // boot frame.
        return () => {};
      }
    }
  }

  onMount(async () => {
    // The synced section folds: a failed write puts the fold back and says
    // so on the shell's error surface, and the first view of the workspace
    // hydrates them (a ticket taken before it is asked for). A peer reload
    // and a workspace switch hydrate from `AppShell`.
    configureSectionFold({ onError: (m) => setAppState("lastError", m) });
    armBootFoldHydration(foldReadTicket());

    // Subscribed FIRST, before any await. The backend emits this
    // before it opens the op log, so a listener armed after the theme
    // round-trip would miss the event on a fast workspace — which is
    // the one case where it would have been free.
    // No `ready()` guard: the render is the only reader of `preview()`
    // and it lives in the not-ready branch, so a late preview is simply
    // never shown. Same shape mobile uses.
    const unlistenPreview = await onPagePreview(setPreview);
    onCleanup(() => unlistenPreview());

    // Hydrate the theme BEFORE the rest of the boot routine so the
    // first painted frame already uses the user's chosen palette
    // — running it in parallel left a perceptible flash where
    // `refresh()` rendered with the static defaults from styles.css.
    const unsubscribeTheme = await hydrateTheme();
    onCleanup(unsubscribeTheme);
    await refresh();

    // Background opener (boot-time) emits `workspace-ready` when it
    // finishes opening `settings.last_workspace`. The picker flow
    // also emits the same event from `set_workspace`.
    const unlisten = await onWorkspaceReady(async () => {
      await refresh();
    });
    onCleanup(() => unlisten());

    // File → Import… (macOS menu). The palette, Settings and the first-run
    // screen call `openImport` too, and the dialog below is the one host.
    const unlistenImport = await onMenuImport(openImport);
    onCleanup(() => unlistenImport());

    // While the background opener is still in flight, **wait** for it.
    //
    // This was a 500 ms `setInterval` — a fallback for a missed
    // `workspace-ready` event, which is a real failure mode (the event
    // can be emitted before this listener exists, or lost to a webview
    // reload mid-boot) and therefore not something to delete. What is
    // gone is the *interval*: a workspace that became ready 10 ms into a
    // tick waited out the remaining 490 ms, on every launch, and each
    // tick was a full `workspace_stats` round-trip.
    //
    // `wait_workspace_ready` is latched in Rust, so it answers the
    // moment the opener publishes and answers immediately if it already
    // has. `false` is "not yet" and loops; a rejection means the backend
    // could not take the wait, which is where the old `refresh()` on a
    // timer is still the right answer.
    if (!ready() && !openFailure()) {
      let cancelled = false;
      onCleanup(() => {
        cancelled = true;
      });
      void (async () => {
        // The same ~20s budget the 40 × 500 ms loop had, spent waiting.
        for (
          let i = 0;
          i < 10 && !cancelled && !ready() && !openFailure();
          i += 1
        ) {
          try {
            await waitWorkspaceReady(2_000);
          } catch {
            // An older backend, or a refused wait. Fall back to asking.
          }
          if (cancelled) return;
          await refresh();
        }
      })();
    }
  });

  return (
    <div class="h-full">
      <Show
        when={checked()}
        fallback={<div class="p-8 opacity-50">Loading…</div>}
      >
        {/* Ready + onboarded → the app. Not ready yet, but a workspace IS
            configured → the background opener is still replaying; show a
            loading screen, never the picker (that reads as "my config was
            lost"). Only run onboarding when there's truly no config (first
            run, or the picked folder was removed). */}
        <Show
          when={ready() && onboarded()}
          fallback={
            <Show
              when={hasConfig()}
              fallback={
                <Onboarding
                  onWorkspacePicked={refresh}
                  onFinish={finishOnboarding}
                />
              }
            >
              {/* A failed open beats both of the below: it is an answer,
                  not a wait. Real content beats a spinner. The preview is today's
                  journal read straight off disk, so it lands in ~10ms
                  whatever the workspace holds, while the op log is
                  still being replayed behind it. The spinner stays as
                  the fallback for a launch with nothing to preview (a
                  fresh workspace, or a day with no journal yet), and
                  the small line at the top is what stops the read-only
                  state from reading as a frozen app. */}
              <Show
                when={openFailure()}
                fallback={
                  <Show
                    when={preview()}
                    fallback={
                      <div class="flex h-full items-center justify-center">
                        <div class="flex items-center gap-3 opacity-60">
                          <div class="h-4 w-4 animate-spin rounded-full border-2 border-(--color-outl-fg)/30 border-t-(--color-outl-fg)/70" />
                          <span class="text-sm">Opening your workspace…</span>
                        </div>
                      </div>
                    }
                  >
                    {(p) => (
                      <div class="h-full overflow-y-auto px-10 py-8">
                        <div class="mx-auto max-w-3xl">
                          <div class="mb-6 flex items-center gap-2 text-xs opacity-50">
                            <div class="h-3 w-3 animate-spin rounded-full border border-(--color-outl-fg)/30 border-t-(--color-outl-fg)/70" />
                            <span>Opening your workspace…</span>
                          </div>
                          <h1 class="mb-4 text-2xl font-semibold text-(--color-outl-fg)/90">
                            {p().page.title}
                          </h1>
                          <PreviewOutline outline={p().outline} />
                        </div>
                      </div>
                    )}
                  </Show>
                }
              >
                {(f) => (
                  <WorkspaceOpenFailed
                    failure={f()}
                    busy={recovering()}
                    pickError={pickError()}
                    onRetry={() => void retryOpen(f())}
                    onChoose={() => void chooseAnother()}
                  />
                )}
              </Show>
            </Show>
          }
        >
          <AppShell />
        </Show>
      </Show>
      <Show when={importOpen()}>
        <ImportModal
          initialDestination={appState.workspace?.storage_root ?? ""}
          onClose={closeImport}
          onOpened={async (path) => {
            await openImportedWorkspace(path);
            // A first-run user is `ready` from here, which ends onboarding.
            await refresh();
            // A returning user's shell is already mounted: show the new journal.
            applyPageState(await openTodayJournal());
          }}
        />
      </Show>
    </div>
  );
}

export default App;
