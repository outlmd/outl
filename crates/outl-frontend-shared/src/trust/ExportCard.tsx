/**
 * "Your notes are yours": the one-click plain Markdown export. Pure:
 * the client passes the call; the busy / done / failed states and the
 * report sentence come from `./export`, which the phone's compact row
 * uses too, so both apps say the same thing the same way.
 */

import { Show } from "solid-js";

import type { ExportReport } from "../api/trust";
import { createExportAction, exportDoneText } from "./export";

export function ExportCard(props: { onExport: () => Promise<ExportReport> }) {
  const { busy, report, error, run } = createExportAction(() => props.onExport());

  return (
    <div class="outl-export">
      <p class="outl-export-lead">
        Your notes are plain Markdown files you own. Export copies every page, journal and
        attachment into a new folder next to your workspace, readable by any editor.
      </p>
      <button type="button" class="outl-export-btn" disabled={busy()} onClick={() => void run()}>
        {busy() ? "Exporting…" : "Export as Markdown"}
      </button>
      <Show when={report()}>
        {(r) => (
          <p class="outl-export-done" role="status">
            {exportDoneText(r())} <code>{r().dir}</code>
          </p>
        )}
      </Show>
      <Show when={error()}>
        <p class="outl-export-error" role="alert">{error()}</p>
      </Show>
    </div>
  );
}
