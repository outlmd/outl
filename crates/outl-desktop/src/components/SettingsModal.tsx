import {
  For,
  Show,
  createEffect,
  createMemo,
  createResource,
  createSignal,
  onMount,
} from "solid-js";

import { listThemes } from "@outl/shared/api/commands";
import {
  getTelemetryEnabled,
  setTelemetryEnabled,
} from "@outl/shared/api/telemetry";
import { CRASH_REPORTS_SETTING } from "@outl/shared/onboarding";
import { installTheme, pickSide, type ThemeConfig, type ThemeMode } from "@outl/shared/theme";

import { setDiagramsMode } from "@outl/shared/diagram";
import { journalTitleFormat, setJournalTitleFormat } from "@outl/shared/journal";

import { getSettings, updateSettings, type Settings } from "../lib/api";
import { appState, setAppState } from "../lib/store";
import { setStreamEnabled, streamEnabled } from "@outl/shared/journal-stream";
import { SyncPanel } from "./SyncPanel";
import { JournalDateFormatField } from "./JournalDateFormatField";
import { rovingKeydown } from "../lib/keyboard-reach";
import { openImport } from "../lib/import";
import { switchWorkspaceHint } from "../lib/switch-workspace";

/**
 * Settings modal, opened via `Cmd/Ctrl+,`.
 *
 * Edits the desktop-local preferences (vim mode, theme, font size).
 * `last_workspace` is shown read-only — it's swapped through the
 * folder dialog (the "Switch…" button, plus File → Switch Workspace… on
 * macOS), not edited as text. The modal is unmounted while
 * `appState.settingsOpen === false` so the resource load only fires
 * the first time the user opens it.
 */
export function SettingsModal(props: {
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
   * disk on every save, so routing this through the modal's Save would
   * make the toggle inert. It writes through its own command instead,
   * the way the backlinks direction button does. `null` while the first
   * read is in flight, so the checkbox is not drawn claiming a state
   * nobody has read yet.
   */
  const [telemetry, setTelemetry] = createSignal<boolean | null>(null);
  const [telemetryBusy, setTelemetryBusy] = createSignal(false);
  /**
   * Separate from `telemetry() === null`, which is also the state while
   * the first read is in flight. Only this one means "we asked and
   * failed", so only this one may put "could not read" in front of
   * somebody whose answer is simply still arriving. Mobile's sheet
   * carries the same pair for the same reason.
   */
  const [telemetryError, setTelemetryError] = createSignal(false);
  // True when an external config manager (Nix / home-manager) owns the file.
  // Read off the draft the backend sent — the same verdict that blocks Save
  // server-side — never re-derived here.
  const managed = createMemo(() => draft()?.managed ?? false);
  let activeTheme: ThemeConfig | null = null;
  let initialDiagrams = "pele";
  const [themes] = createResource(async () => {
    try {
      return await listThemes();
    } catch {
      return [] as string[];
    }
  });

  /**
   * Which side of the light/dark pair is actually painted right now.
   * Reuses `pickSide` — the one function that answers "which side am
   * I on" (`installTheme` in `App.tsx` calls the same function) —
   * rather than re-deriving the OS-appearance check here, which is
   * exactly the "two answers to one question" defect class RFC 0022
   * exists to remove.
   *
   * Reads `theme_mode` straight off the draft (not a separate fetch):
   * the modal now owns that field, so the moment the user flips the
   * mode selector this must follow it live, the same way it already
   * follows an OS appearance change.
   */
  const renderedSide = createMemo(() =>
    pickSide(
      (draft()?.theme_mode ?? "auto") as ThemeMode,
      !window.matchMedia("(prefers-color-scheme: dark)").matches,
    ),
  );

  function themeConfig(s: Settings): ThemeConfig {
    return {
      mode: s.theme_mode as ThemeMode,
      preset: s.theme,
      presetDark: s.theme_dark,
    };
  }

  let initialTitleFormat = "";

  const titleFormatRejected = () =>
    initialTitleFormat !== "" &&
    (draft()?.journal_title_format ?? "").trim() === initialTitleFormat &&
    journalTitleFormat() === null;

  function close(restore = true) {
    if (restore && activeTheme) void installTheme(activeTheme);
    if (restore) setDiagramsMode(initialDiagrams);
    setAppState("settingsOpen", false);
  }

  onMount(async () => {
    try {
      const s = await getSettings();
      activeTheme = themeConfig(s);
      initialDiagrams = s.diagrams === "off" ? "off" : "pele";
      initialTitleFormat = (s.journal_title_format ?? "").trim();
      setDiagramsMode(initialDiagrams);
      setDraft(s);
    } catch (e) {
      setAppState("lastError", e instanceof Error ? e.message : String(e));
      close();
    }
  });

  /**
   * Its own read, for the same reason it has its own write: the flag is
   * not in `Settings`.
   *
   * On every open, not `onMount`: `AppShell` mounts this component for
   * the app's lifetime and only `<Show>` gates its markup, so an
   * `onMount` read happens once at boot — and this value lives in a file
   * another process writes (`outl telemetry off` in a terminal, a
   * hand-edited `config.toml`), so a boot-time answer can be wrong with
   * nothing in this window having changed it. Mobile's sheet re-reads on
   * open for the same reason.
   *
   * A failure leaves the state unknown rather than falling back: the
   * default is `true`, so a guess would show "on" to someone who turned
   * it off.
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
        setAppState("lastError", e instanceof Error ? e.message : String(e));
      }
    })();
  });

  /**
   * Keep the workspace path honest across a switch. The draft is read once
   * at mount, and a switch (the button below or File → Switch Workspace…
   * on macOS) happens outside it, so without this the modal would show the
   * workspace just left and Save would write that path back. Only
   * `last_workspace` is refreshed: the rest of the draft may hold edits
   * the user has not saved.
   */
  createEffect(() => {
    if (!appState.settingsOpen) return;
    void (async () => {
      try {
        const { last_workspace } = await getSettings();
        setDraft((d) => (d ? { ...d, last_workspace } : d));
      } catch {
        // The mount read reports a broken settings file; keep what we have.
      }
    })();
  });

  /**
   * Flip the crash-reporting flag, moving the checkbox only once the
   * write has landed.
   *
   * No optimistic update: a save that fails would leave the box reading
   * "off" over a reporter that is still on, which is the one thing this
   * row must never say.
   */
  async function toggleTelemetry(next: boolean) {
    if (telemetryBusy()) return;
    setTelemetryBusy(true);
    try {
      setTelemetry(await setTelemetryEnabled(next));
      setTelemetryError(false);
    } catch (e) {
      setTelemetryError(true);
      setAppState("lastError", e instanceof Error ? e.message : String(e));
    } finally {
      setTelemetryBusy(false);
    }
  }

  /**
   * Apply a theme to the live document as soon as the user picks
   * it from the dropdown, so they can preview without committing.
   * Save (or Cancel) is what persists / reverts.
   */
  async function previewTheme(next: ThemeConfig) {
    try {
      await installTheme(next);
    } catch (e) {
      setAppState("lastError", e instanceof Error ? e.message : String(e));
    }
  }

  /**
   * Close only once the workspace really changed. The draft still holds
   * the old `last_workspace`, and Save writes that field back, so leaving
   * the modal open over a new workspace would let the next Save point the
   * app at the one just left. A cancelled dialog or a failure (already on
   * the toast) keeps the modal and its unsaved edits as they were.
   */
  async function switchWorkspace() {
    if (await props.onSwitchWorkspace()) close();
  }

  async function save() {
    const d = draft();
    if (!d) return;
    setBusy(true);
    try {
      const persisted = await updateSettings(d);
      activeTheme = themeConfig(persisted);
      setDiagramsMode(persisted.diagrams);
      // The backend refused anything invalid, so draw with it at once.
      const saved = (persisted.journal_title_format ?? "").trim();
      if (saved !== initialTitleFormat) setJournalTitleFormat(saved);
      setDraft(persisted);
      await installTheme(activeTheme);
      close(false);
    } catch (e) {
      setAppState("lastError", e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Show when={appState.settingsOpen}>
      <div
        class="fixed inset-0 z-50 flex items-start justify-center bg-black/50 backdrop-blur-sm"
        onClick={(e) => {
          if (e.target === e.currentTarget) close();
        }}
      >
        <div class="mt-24 flex max-h-[calc(100vh-7rem)] w-[480px] max-w-[90vw] flex-col overflow-hidden rounded-lg border border-(--color-outl-fg)/15 bg-(--color-outl-bg-elev)/95 shadow-2xl">
          <header class="shrink-0 border-b border-(--color-outl-fg)/10 px-5 py-3">
            <h2 class="text-lg font-semibold">Settings</h2>
          </header>

          <Show
            when={draft()}
            fallback={<div class="px-5 py-6 opacity-60">Loading…</div>}
          >
            <div
              class="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4"
              onKeyDown={(e) => rovingKeydown(e, "vertical", { includeFields: true })}
            >
              <Show when={managed()}>
                <div class="rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-3 py-2 text-chrome-secondary leading-relaxed">
                  These settings are managed externally (by Nix / home-manager),
                  so changes made here are not saved. Edit them in your Nix
                  config —{" "}
                  <code class="font-mono">programs.outl.settings</code>{" "}
                  — and rebuild. A theme you pick below still previews live but
                  won't persist.
                </div>
              </Show>
              <label class="flex items-center justify-between gap-4">
                <div>
                  <div class="text-chrome font-medium">Vim mode</div>
                  <div class="text-chrome-secondary opacity-60">
                    Modal keybindings inside the block editor. Off by default.
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={draft()!.vim_mode}
                  onChange={(e) =>
                    setDraft({ ...draft()!, vim_mode: e.currentTarget.checked })
                  }
                  class="h-4 w-4"
                />
              </label>

              <div>
                <div class="mb-1 text-chrome font-medium">Theme</div>

                <label class="mb-2 block">
                  <div class="mb-1 text-chrome-secondary opacity-60">Mode</div>
                  <select
                    value={draft()!.theme_mode}
                    onChange={(e) => {
                      const d = draft()!;
                      const nextMode = e.currentTarget.value as ThemeMode;
                      const next = { ...d, theme_mode: nextMode };
                      setDraft(next);
                      void previewTheme(themeConfig(next));
                    }}
                    class="w-full rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2 py-1 text-chrome outline-none focus:border-(--color-outl-fg)/30"
                  >
                    <option value="auto">Auto — follow the OS appearance</option>
                    <option value="light">Light</option>
                    <option value="dark">Dark</option>
                  </select>
                </label>

                <div class="grid grid-cols-2 gap-3">
                  <label class="block">
                    <div class="mb-1 text-chrome-secondary opacity-60">
                      Light
                      <Show when={renderedSide() === "light"}> — active</Show>
                    </div>
                    <select
                      value={draft()!.theme}
                      onChange={(e) => {
                        const next = e.currentTarget.value;
                        const updated = { ...draft()!, theme: next };
                        setDraft(updated);
                        void previewTheme(themeConfig(updated));
                      }}
                      class="w-full rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2 py-1 text-chrome outline-none focus:border-(--color-outl-fg)/30"
                    >
                      <For each={themes() ?? []}>
                        {(name) => <option value={name}>{name}</option>}
                      </For>
                    </select>
                  </label>

                  <label class="block">
                    <div class="mb-1 text-chrome-secondary opacity-60">
                      Dark
                      <Show when={renderedSide() === "dark"}> — active</Show>
                    </div>
                    <select
                      value={draft()!.theme_dark}
                      onChange={(e) => {
                        const next = e.currentTarget.value;
                        const updated = { ...draft()!, theme_dark: next };
                        setDraft(updated);
                        void previewTheme(themeConfig(updated));
                      }}
                      class="w-full rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2 py-1 text-chrome outline-none focus:border-(--color-outl-fg)/30"
                    >
                      <For each={themes() ?? []}>
                        {(name) => <option value={name}>{name}</option>}
                      </For>
                    </select>
                  </label>
                </div>

                <div class="mt-1 text-chrome-secondary opacity-50">
                  Live preview — pick to see, Save to persist, Cancel to revert.
                  "Active" marks the side currently on screen for the chosen
                  mode.
                </div>
              </div>

              <label class="block">
                <div class="mb-1 text-chrome font-medium">Diagrams</div>
                <select
                  aria-label="Diagrams"
                  value={draft()!.diagrams === "off" ? "off" : "pele"}
                  onChange={(e) => {
                    const diagrams = e.currentTarget.value === "off" ? "off" : "pele";
                    setDraft({ ...draft()!, diagrams });
                    setDiagramsMode(diagrams);
                  }}
                  class="w-full rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2 py-1 text-chrome outline-none focus:border-(--color-outl-fg)/30"
                >
                  <option value="pele">Pele</option>
                  <option value="off">Off</option>
                </select>
                <div class="mt-1 text-chrome-secondary opacity-50">
                  Mermaid fences. Off leaves the highlighted source. Applies as you pick it. Cancel puts the previous choice back.
                </div>
              </label>

              <JournalDateFormatField
                value={draft()!.journal_title_format ?? ""}
                rejected={titleFormatRejected()}
                onInput={(journal_title_format) =>
                  setDraft({ ...draft()!, journal_title_format })
                }
              />

              <label class="block">
                <div class="mb-1 text-chrome font-medium">Font size (px)</div>
                <input
                  type="number"
                  min={10}
                  max={32}
                  value={draft()!.font_size}
                  onInput={(e) =>
                    setDraft({
                      ...draft()!,
                      font_size: Number(e.currentTarget.value) || 15,
                    })
                  }
                  class="w-24 rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2 py-1 text-chrome outline-none focus:border-(--color-outl-fg)/30"
                />
              </label>

              <div>
                <div class="text-chrome font-medium">Workspace</div>
                <div class="mt-1 flex items-center gap-2">
                  <div class="min-w-0 flex-1 truncate rounded bg-(--color-outl-fg)/5 px-2 py-1 font-mono text-chrome-secondary opacity-70">
                    {draft()!.last_workspace ?? "(none)"}
                  </div>
                  <button
                    type="button"
                    onClick={() => void switchWorkspace()}
                    class="shrink-0 rounded bg-(--color-outl-fg)/15 px-3 py-1 text-chrome-secondary font-medium active:bg-(--color-outl-fg)/25"
                  >
                    Switch…
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      close();
                      openImport();
                    }}
                    class="shrink-0 rounded bg-(--color-outl-fg)/15 px-3 py-1 text-chrome-secondary font-medium active:bg-(--color-outl-fg)/25"
                  >
                    Import notes…
                  </button>
                </div>
                <div class="mt-1 text-chrome-secondary opacity-50">
                  {switchWorkspaceHint()}
                </div>
              </div>

              <label class="flex items-center justify-between gap-4">
                <div>
                  <div class="text-chrome font-medium">Continuous journal</div>
                  <div class="text-chrome-secondary opacity-60">
                    Scroll past the end of a day to read the days before it.
                    Turn it off to see one day at a time. This device only,
                    applied as soon as you flip it.
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={streamEnabled()}
                  onChange={(e) => setStreamEnabled(e.currentTarget.checked)}
                  class="h-4 w-4"
                />
              </label>

              <label class="flex items-center justify-between gap-4">
                <div>
                  <div class="text-chrome font-medium">Reminder notifications</div>
                  <div class="text-chrome-secondary opacity-60">
                    Deliver <code class="font-mono">remind::</code> rules as OS
                    notifications on this device. The system asks for permission
                    the first time one fires. Turn it off to keep the rules
                    tracked without being interrupted.
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={draft()!.reminders_enabled}
                  onChange={(e) =>
                    setDraft({
                      ...draft()!,
                      reminders_enabled: e.currentTarget.checked,
                    })
                  }
                  class="h-4 w-4"
                />
              </label>

              <label class="block">
                <div class="mb-1 text-chrome font-medium">Quiet hours</div>
                <input
                  type="text"
                  placeholder="22:00-07:00"
                  value={draft()!.reminders_quiet_hours}
                  onInput={(e) =>
                    setDraft({
                      ...draft()!,
                      reminders_quiet_hours: e.currentTarget.value,
                    })
                  }
                  class="w-40 rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2 py-1 font-mono text-chrome outline-none focus:border-(--color-outl-fg)/30"
                />
                <div class="mt-1 text-chrome-secondary opacity-50">
                  A reminder landing inside this window waits for the window to
                  end — it is never dropped. Leave empty for none.
                </div>
              </label>

              <label class="block">
                <div class="mb-1 text-chrome font-medium">Sync transport</div>
                <select
                  value={draft()!.sync_transport}
                  onChange={(e) =>
                    setDraft({
                      ...draft()!,
                      sync_transport: e.currentTarget.value,
                    })
                  }
                  class="w-full rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2 py-1 text-chrome outline-none focus:border-(--color-outl-fg)/30"
                >
                  <option value="iroh">iroh — direct P2P (default)</option>
                  <option value="file">file — iCloud / shared folder</option>
                </select>
                <div class="mt-1 text-chrome-secondary opacity-50">
                  iroh syncs device-to-device over QUIC; file relies on a synced
                  folder. Takes effect after the app restarts.
                </div>
              </label>

              <SyncPanel />

              {/* Privacy (RFC 0377). Reporting is on by default, so this
                  section is the disclosure the opt-out footing rests on,
                  not a preference among others. The copy is
                  `@outl/shared/onboarding`'s — mobile renders the same
                  sentences, and three of outl's privacy declarations go
                  to an app store, so a client must not phrase it. */}
              <div>
                <div class="mb-1 text-chrome font-medium">Privacy</div>
                <label class="flex items-center justify-between gap-4">
                  <div>
                    <div class="text-chrome font-medium">
                      {CRASH_REPORTS_SETTING.title}
                    </div>
                    {/* An unchecked box is a claim, and on a failed read
                        it is the wrong one: reporting defaults to on, so
                        "off, and locked" is the one thing this row must
                        never say. The sentence is the catalog's, so both
                        clients fail the same way. */}
                    <div class="text-chrome-secondary opacity-60">
                      <Show
                        when={!telemetryError()}
                        fallback={CRASH_REPORTS_SETTING.unavailable}
                      >
                        {CRASH_REPORTS_SETTING.body}
                      </Show>
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    checked={telemetry() === true}
                    disabled={telemetry() === null || telemetryBusy()}
                    onChange={(e) =>
                      void toggleTelemetry(e.currentTarget.checked)
                    }
                    class="h-4 w-4"
                  />
                </label>
                <div class="mt-1 text-chrome-secondary opacity-50">
                  Saved as soon as you flip it — this one is not part of
                  Save or Cancel.
                </div>
              </div>
            </div>
          </Show>

          <footer class="flex shrink-0 justify-end gap-2 border-t border-(--color-outl-fg)/10 px-5 py-3">
            <button
              type="button"
              onClick={() => close()}
              class="rounded px-3 py-1 text-chrome opacity-70 hover:opacity-100"
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={() => void save()}
              disabled={busy() || !draft() || managed()}
              title={managed() ? "Managed externally by Nix / home-manager" : undefined}
              class="rounded bg-(--color-outl-fg)/15 px-3 py-1 text-chrome font-medium active:bg-(--color-outl-fg)/25 disabled:opacity-50"
            >
              {busy() ? "Saving…" : "Save"}
            </button>
          </footer>
        </div>
      </div>
    </Show>
  );
}
