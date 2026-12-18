import { createEffect, createMemo, createResource, createSignal, onMount } from "solid-js";

import { listThemes } from "@outl/shared/api/commands";
import { getTelemetryEnabled, setTelemetryEnabled } from "@outl/shared/api/telemetry";
import { setDiagramsMode } from "@outl/shared/diagram";
import { journalTitleFormat, setJournalTitleFormat } from "@outl/shared/journal";
import { installTheme, pickSide, type ThemeConfig, type ThemeMode } from "@outl/shared/theme";

import { getSettings, updateSettings, type Settings } from "../../lib/api";
import { appState, setAppState } from "../../lib/store";

function errorMessage(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

function themeConfig(s: Settings): ThemeConfig {
  return { mode: s.theme_mode as ThemeMode, preset: s.theme, presetDark: s.theme_dark };
}

/**
 * Everything the Settings window knows, in one place, so a pane can be
 * unmounted (only the active one renders) without losing an edit.
 *
 * Panes read and write through this object and never hold state of their
 * own. Created once by `SettingsModal`, which `AppShell` mounts for the
 * app's lifetime.
 */
export function createSettingsState(props: {
  /** Runs the switch flow; resolves `true` once the workspace changed. */
  onSwitchWorkspace: () => Promise<boolean>;
}) {
  const [draft, setDraft] = createSignal<Settings | null>(null);
  const [busy, setBusy] = createSignal(false);
  /**
   * Crash reporting is **not** part of `draft()`, deliberately.
   *
   * The flat `Settings` wire shape does not model `[telemetry]` and
   * `settings.rs::restore_unmodeled_sections` puts the section back from
   * disk on every save, so routing this through Save would make the
   * toggle inert. It writes through its own command instead. `null`
   * while the first read is in flight, so the switch is not drawn
   * claiming a state nobody has read yet.
   */
  const [telemetry, setTelemetry] = createSignal<boolean | null>(null);
  const [telemetryBusy, setTelemetryBusy] = createSignal(false);
  /**
   * Separate from `telemetry() === null`, which is also the state while
   * the first read is in flight. Only this one means "we asked and
   * failed", so only this one may put "could not read" in front of
   * somebody whose answer is simply still arriving.
   */
  const [telemetryError, setTelemetryError] = createSignal(false);
  // The same verdict that blocks Save server-side, never re-derived here.
  const managed = createMemo(() => draft()?.managed ?? false);
  const [themes] = createResource(async () => {
    try {
      return await listThemes();
    } catch {
      return [] as string[];
    }
  });

  // What is on disk, as of the last read or save: what Cancel / Esc put back.
  let persisted: Settings | null = null;
  let activeTheme: ThemeConfig | null = null;
  let initialDiagrams = "pele";
  let initialTitleFormat = "";
  // Set by a successful save so the open -> closed transition that follows
  // keeps the previews instead of reverting them.
  let committed = false;

  /**
   * Which side of the light/dark pair is painted right now. Reuses
   * `pickSide`, the one function that answers "which side am I on",
   * rather than re-deriving the OS-appearance check here.
   */
  const renderedSide = createMemo(() =>
    pickSide(
      (draft()?.theme_mode ?? "auto") as ThemeMode,
      !window.matchMedia("(prefers-color-scheme: dark)").matches,
    ),
  );

  const titleFormatRejected = () =>
    initialTitleFormat !== "" &&
    (draft()?.journal_title_format ?? "").trim() === initialTitleFormat &&
    journalTitleFormat() === null;

  function adopt(s: Settings) {
    persisted = s;
    activeTheme = themeConfig(s);
    initialDiagrams = s.diagrams === "off" ? "off" : "pele";
    initialTitleFormat = (s.journal_title_format ?? "").trim();
  }

  /** Put back what is on disk: theme, diagrams, and the unsaved edits. */
  function revertPreviews() {
    if (activeTheme) void installTheme(activeTheme);
    setDiagramsMode(initialDiagrams);
    if (persisted) setDraft(persisted);
  }

  /**
   * Revert on the open -> closed transition, whichever path flipped the
   * flag. The Esc cascade in `chrome-handlers.ts` and the gear / `Cmd+,`
   * toggle set `settingsOpen` directly and never see this module, so
   * reverting inside a `close()` helper alone left an Esc-cancelled
   * theme painted on screen and never saved.
   */
  let wasOpen = false;
  createEffect(() => {
    const open = appState.settingsOpen;
    if (wasOpen && !open && !committed) revertPreviews();
    if (open && !wasOpen) committed = false;
    wasOpen = open;
  });

  function close() {
    setAppState("settingsOpen", false);
  }

  onMount(async () => {
    try {
      const s = await getSettings();
      adopt(s);
      setDiagramsMode(initialDiagrams);
      setDraft(s);
    } catch (e) {
      setAppState("lastError", errorMessage(e));
      close();
    }
  });

  /**
   * Its own read, for the same reason it has its own write: the flag is
   * not in `Settings`. On every open, not `onMount`: `AppShell` mounts
   * this for the app's lifetime and the value lives in a file another
   * process writes (`outl telemetry off`, a hand edit), so a boot-time
   * answer can be wrong. A failure leaves the state unknown rather than
   * falling back: the default is `true`, so a guess would show "on" to
   * someone who turned it off.
   */
  createEffect(() => {
    if (!appState.settingsOpen) return;
    void (async () => {
      try {
        setTelemetry(await getTelemetryEnabled());
        setTelemetryError(false);
      } catch (e) {
        setTelemetry(null);
        setTelemetryError(true);
        setAppState("lastError", errorMessage(e));
      }
    })();
  });

  /**
   * Keep the workspace path honest across a switch. A switch happens
   * outside the draft, so without this the window would show the
   * workspace just left and Save would write that path back. Only
   * `last_workspace` is refreshed: the rest of the draft may hold edits.
   */
  createEffect(() => {
    if (!appState.settingsOpen) return;
    void (async () => {
      try {
        const { last_workspace } = await getSettings();
        if (persisted) persisted = { ...persisted, last_workspace };
        setDraft((d) => (d ? { ...d, last_workspace } : d));
      } catch {
        // The mount read reports a broken settings file; keep what we have.
      }
    })();
  });

  /** Flip crash reporting, moving the switch only once the write landed. */
  async function toggleTelemetry(next: boolean) {
    if (telemetryBusy()) return;
    setTelemetryBusy(true);
    try {
      setTelemetry(await setTelemetryEnabled(next));
      setTelemetryError(false);
    } catch (e) {
      setTelemetryError(true);
      setAppState("lastError", errorMessage(e));
    } finally {
      setTelemetryBusy(false);
    }
  }

  /** Apply a theme to the live document so the user previews without committing. */
  async function previewTheme(next: ThemeConfig) {
    try {
      await installTheme(next);
    } catch (e) {
      setAppState("lastError", errorMessage(e));
    }
  }

  function patch(change: Partial<Settings>) {
    setDraft((d) => (d ? { ...d, ...change } : d));
  }

  function patchTheme(change: Partial<Settings>) {
    const d = draft();
    if (!d) return;
    const next = { ...d, ...change };
    setDraft(next);
    void previewTheme(themeConfig(next));
  }

  function setDiagrams(value: string) {
    const diagrams = value === "off" ? "off" : "pele";
    patch({ diagrams });
    setDiagramsMode(diagrams);
  }

  /**
   * Close only once the workspace really changed. The draft still holds
   * the old `last_workspace`, and Save writes that field back, so leaving
   * the window open over a new workspace would let the next save point
   * the app at the one just left. A cancelled dialog or a failure keeps
   * the window and its unsaved edits as they were.
   */
  async function switchWorkspace() {
    if (await props.onSwitchWorkspace()) close();
  }

  async function save() {
    const d = draft();
    if (!d) return;
    setBusy(true);
    try {
      const persistedNow = await updateSettings(d);
      const before = initialTitleFormat;
      adopt(persistedNow);
      setDiagramsMode(persistedNow.diagrams);
      // The backend refused anything invalid, so draw with it at once.
      const saved = (persistedNow.journal_title_format ?? "").trim();
      if (saved !== before) setJournalTitleFormat(saved);
      // Live: the sidebar calendar and the date picker read it off the workspace summary.
      if (appState.workspace) {
        const ws = persistedNow.week_start;
        setAppState("workspace", "week_start", ws === "monday" || ws === "sunday" ? ws : null);
      }
      setDraft(persistedNow);
      await installTheme(activeTheme!);
      committed = true;
      close();
    } catch (e) {
      setAppState("lastError", errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return {
    draft,
    patch,
    patchTheme,
    setDiagrams,
    busy,
    managed,
    themes,
    renderedSide,
    titleFormatRejected,
    telemetry,
    telemetryBusy,
    telemetryError,
    toggleTelemetry,
    switchWorkspace,
    save,
    close,
  };
}

export type SettingsState = ReturnType<typeof createSettingsState>;
