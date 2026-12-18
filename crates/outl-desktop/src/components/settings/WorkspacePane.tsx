import type { JSX } from "solid-js";

import { openImport } from "../../lib/import";
import { hasNativeMenu } from "../../lib/switch-workspace";
import { PANE_BUTTON_CLASS, SettingsCard, SettingsRow } from "./controls";
import type { SettingsState } from "./settings-state";

export function WorkspacePane(props: { s: SettingsState }): JSX.Element {
  return (
    <SettingsCard>
      <SettingsRow title="Location" stacked hint={
          hasNativeMenu()
            ? "Folder that holds your notes. File → Switch Workspace… works too."
            : "Folder that holds your notes."
        }>
        <div class="flex items-center gap-2">
          <div class="min-w-0 flex-1 truncate rounded-md bg-(--color-outl-fg)/5 px-2.5 py-1.5 font-mono text-chrome-secondary select-text">
            {props.s.draft()!.last_workspace ?? "(none)"}
          </div>
          <button type="button" onClick={() => void props.s.switchWorkspace()} class={PANE_BUTTON_CLASS}>
            Switch…
          </button>
          <button
            type="button"
            onClick={() => {
              // Close first, so the previews revert and the import
              // window is not painted under this one.
              props.s.close();
              openImport();
            }}
            class={PANE_BUTTON_CLASS}
          >
            Import notes…
          </button>
        </div>
      </SettingsRow>
    </SettingsCard>
  );
}
