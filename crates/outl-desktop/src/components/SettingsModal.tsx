import { Match, Show, Switch, type JSX } from "solid-js";

import { appState, setAppState } from "../lib/store";
import { AppearancePane } from "./settings/AppearancePane";
import { EditorPane } from "./settings/EditorPane";
import { JournalPane } from "./settings/JournalPane";
import { PrivacyPane } from "./settings/PrivacyPane";
import { RemindersPane } from "./settings/RemindersPane";
import { SettingsNav } from "./settings/SettingsNav";
import { SyncPane } from "./settings/SyncPane";
import { WorkspacePane } from "./settings/WorkspacePane";
import { SETTINGS_SECTIONS } from "./settings/sections";
import { createSettingsState, type SettingsState } from "./settings/settings-state";
import { rovingKeydown } from "../lib/keyboard-reach";

/**
 * Settings window, opened via `Cmd/Ctrl+,`: a sidebar of panes and the
 * active pane on the right.
 *
 * Only this shell lives here. The draft, the telemetry read, the
 * theme / diagram previews and the save / revert rules are in
 * `settings/settings-state.ts`; each pane is a `settings/*Pane.tsx`.
 * `AppShell` mounts the component for the app's lifetime and only
 * `<Show>` gates its markup.
 */
export function SettingsModal(props: {
  /** Runs the switch flow; resolves `true` once the workspace changed. */
  onSwitchWorkspace: () => Promise<boolean>;
}): JSX.Element {
  const s = createSettingsState(props);

  const section = () =>
    SETTINGS_SECTIONS.find((x) => x.id === appState.settingsSection) ?? SETTINGS_SECTIONS[0];

  /** Same close path as Cancel, so the previews revert before the plugin screen opens over it. */
  function openPlugins() {
    s.close();
    setAppState("marketplaceOpen", true);
  }

  return (
    <Show when={appState.settingsOpen}>
      <div
        class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 backdrop-blur-sm"
        onClick={(e) => {
          if (e.target === e.currentTarget) s.close();
        }}
      >
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Settings"
          class="flex h-[620px] max-h-[calc(100vh-2rem)] w-[880px] max-w-[calc(100vw-2rem)] flex-col overflow-hidden rounded-pop border border-(--color-outl-fg)/15 bg-(--color-outl-bg-elev) shadow-pop"
        >
          <div class="flex min-h-0 flex-1">
            <SettingsNav onClose={() => s.close()} onOpenPlugins={openPlugins} />
            <div class="relative flex min-w-0 flex-1 flex-col">
              <Show
                when={s.draft()}
                fallback={<div class="px-8 py-6 opacity-60">Loading…</div>}
              >
                <div
                  class="min-h-0 flex-1 overflow-y-auto px-8 py-6"
                  onKeyDown={(e) => rovingKeydown(e, "vertical", { includeFields: true })}
                >
                  <Show when={s.managed()}>
                    <div class="mb-4 rounded-md border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-3 py-2 text-chrome-secondary leading-relaxed">
                      These settings are managed externally (by Nix / home-manager), so changes
                      made here are not saved. Edit them in your Nix config,{" "}
                      <code class="font-mono">programs.outl.settings</code>, and rebuild. A theme
                      you pick still previews live but won't persist.
                    </div>
                  </Show>
                  <header class="mb-5 flex items-baseline justify-between gap-4 border-b border-(--color-outl-fg)/10 pb-4">
                    <h2 class="text-2xl font-semibold">{section().label}</h2>
                    <div class="text-chrome text-(--color-outl-fg-dim)">{section().subtitle}</div>
                  </header>
                  <PaneBody s={s} />
                </div>
                {/* Reads as "more below" when a card is cut by the footer. */}
                <div
                  aria-hidden="true"
                  class="pointer-events-none absolute inset-x-0 bottom-0 h-8 bg-gradient-to-t from-(--color-outl-bg-elev) to-transparent"
                />
              </Show>
            </div>
          </div>

          <footer class="flex shrink-0 items-center justify-between gap-4 border-t border-(--color-outl-fg)/10 px-6 py-3">
            <div class="min-w-0 truncate font-mono text-chrome-secondary text-(--color-outl-fg-dim) select-text">
              {s.draft()?.config_path}
            </div>
            <div class="flex shrink-0 items-center gap-3">
              <button
                type="button"
                onClick={() => s.close()}
                class="px-2 py-1.5 text-chrome text-(--color-outl-fg-dim) hover:text-(--color-outl-fg)"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => void s.save()}
                disabled={s.busy() || !s.draft() || s.managed()}
                title={s.managed() ? "Managed externally by Nix / home-manager" : undefined}
                class="rounded-md bg-(--color-outl-accent) px-3 py-1.5 text-chrome font-medium text-(--color-outl-accent-fg) disabled:opacity-50"
              >
                {s.busy() ? "Saving…" : "Save changes"}
              </button>
            </div>
          </footer>
        </div>
      </div>
    </Show>
  );
}

/** Only the active pane renders: a hidden one would still hold focusable controls. */
function PaneBody(props: { s: SettingsState }): JSX.Element {
  return (
    <Switch>
      <Match when={appState.settingsSection === "appearance"}>
        <AppearancePane s={props.s} />
      </Match>
      <Match when={appState.settingsSection === "editor"}>
        <EditorPane s={props.s} />
      </Match>
      <Match when={appState.settingsSection === "journal"}>
        <JournalPane s={props.s} />
      </Match>
      <Match when={appState.settingsSection === "reminders"}>
        <RemindersPane s={props.s} />
      </Match>
      <Match when={appState.settingsSection === "workspace"}>
        <WorkspacePane s={props.s} />
      </Match>
      <Match when={appState.settingsSection === "sync"}>
        <SyncPane s={props.s} />
      </Match>
      <Match when={appState.settingsSection === "privacy"}>
        <PrivacyPane s={props.s} />
      </Match>
    </Switch>
  );
}
