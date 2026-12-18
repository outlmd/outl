import type { JSX } from "solid-js";

import { SyncPanel } from "../SyncPanel";
import { Segmented, SettingsCard, SettingsRow } from "./controls";
import type { SettingsState } from "./settings-state";

const TRANSPORTS = [
  { value: "iroh", label: "iroh" },
  { value: "file", label: "file" },
] as const;

export function SyncPane(props: { s: SettingsState }): JSX.Element {
  return (
    <>
      <SettingsCard>
        <SettingsRow
          title="Sync transport"
          hint="iroh syncs device to device over QUIC (default). file relies on a synced folder such as iCloud Drive. Takes effect after the app restarts."
        >
          <Segmented
            label="Sync transport"
            value={props.s.draft()!.sync_transport === "file" ? "file" : "iroh"}
            options={TRANSPORTS}
            onChange={(sync_transport) => props.s.patch({ sync_transport })}
          />
        </SettingsRow>
      </SettingsCard>
      <SyncPanel />
    </>
  );
}
