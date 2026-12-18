import type { JSX } from "solid-js";

import { Segmented, SettingsCard, SettingsRow, Toggle } from "./controls";
import type { SettingsState } from "./settings-state";

const DIAGRAMS = [
  { value: "pele", label: "Pele" },
  { value: "off", label: "Off" },
] as const;

export function EditorPane(props: { s: SettingsState }): JSX.Element {
  const d = () => props.s.draft()!;
  return (
    <SettingsCard>
      <SettingsRow
        title="Diagrams"
        hint="Mermaid fences. Off leaves the highlighted source. Applies as you pick it, and Cancel puts the previous choice back."
      >
        <Segmented
          label="Diagrams"
          value={d().diagrams === "off" ? "off" : "pele"}
          options={DIAGRAMS}
          onChange={(v) => props.s.setDiagrams(v)}
        />
      </SettingsRow>
      <SettingsRow
        title="Vim mode"
        hint="Modal keybindings inside the block editor. Off by default."
      >
        <Toggle
          label="Vim mode"
          checked={d().vim_mode}
          onChange={(vim_mode) => props.s.patch({ vim_mode })}
        />
      </SettingsRow>
    </SettingsCard>
  );
}
