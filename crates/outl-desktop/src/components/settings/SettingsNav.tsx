import { For, Show, type JSX } from "solid-js";

import { rovingKeydown } from "../../lib/keyboard-reach";
import { appState, setAppState } from "../../lib/store";
import { NavIcon } from "./nav-icons";
import { SETTINGS_SECTIONS } from "./sections";

const ITEM_CLASS =
  "flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-chrome transition-colors";

/**
 * The sidebar: one button per pane, then the door to the plugin screen,
 * then Close. Arrow keys walk the buttons (`rovingKeydown`), Tab reaches
 * them like any other control.
 */
export function SettingsNav(props: {
  onClose: () => void;
  onOpenPlugins: () => void;
}): JSX.Element {
  return (
    <nav
      aria-label="Settings sections"
      class="flex w-[260px] shrink-0 flex-col border-r border-(--color-outl-fg)/10 px-3 py-4"
      onKeyDown={(e) => rovingKeydown(e, "vertical")}
    >
      <div class="mb-3 px-3 text-chrome-tertiary font-semibold uppercase tracking-widest text-(--color-outl-fg-dim)">
        Settings
      </div>
      <div class="space-y-1">
        <For each={SETTINGS_SECTIONS}>
          {(section) => (
            <button
              type="button"
              aria-current={appState.settingsSection === section.id ? "page" : undefined}
              onClick={() => setAppState("settingsSection", section.id)}
              class={ITEM_CLASS}
              classList={{
                "bg-(--color-selected)/20": appState.settingsSection === section.id,
                "text-(--color-outl-fg-dim) hover:bg-(--color-outl-fg)/5 hover:text-(--color-outl-fg)":
                  appState.settingsSection !== section.id,
              }}
            >
              <NavIcon name={section.id} />
              <span class="flex-1">{section.label}</span>
              <Show
                when={
                  section.id === "sync" &&
                  appState.syncOnlineCount !== null &&
                  appState.syncOnlineCount > 0
                }
              >
                <span class="rounded-full bg-(--color-selected)/25 px-2 py-0.5 text-chrome-tertiary">
                  {appState.syncOnlineCount} online
                </span>
              </Show>
            </button>
          )}
        </For>
      </div>
      <div class="my-3 border-t border-(--color-outl-fg)/10" />
      <button
        type="button"
        onClick={() => props.onOpenPlugins()}
        class={`${ITEM_CLASS} text-(--color-outl-fg-dim) hover:bg-(--color-outl-fg)/5 hover:text-(--color-outl-fg)`}
      >
        <NavIcon name="plugins" />
        <span class="flex-1">Plugins</span>
        <NavIcon name="external" />
      </button>
      <div class="mt-auto flex items-center justify-between px-3 pt-4 text-chrome-secondary text-(--color-outl-fg-dim)">
        <button type="button" onClick={() => props.onClose()} class="hover:text-(--color-outl-fg)">
          Close
        </button>
        <kbd class="rounded border border-(--color-outl-fg)/20 px-1.5 py-0.5 font-mono text-chrome-tertiary">
          Esc
        </kbd>
      </div>
    </nav>
  );
}
