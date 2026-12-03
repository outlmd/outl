/**
 * A quiet footer row: copy the workspace out as plain Markdown. The states
 * and the report sentence are the shared ones `<ExportCard />` uses; only
 * the row's shape is the phone's.
 */

import { Show } from "solid-js";

import type { ExportReport } from "@outl/shared/api/trust";
import { createExportAction, exportDoneText } from "@outl/shared/trust";

import { ChevronRightIcon, DownloadIcon } from "./icons";

export function ExportRow(props: { onExport: () => Promise<ExportReport> }) {
  const { busy, report, error, run } = createExportAction(() => props.onExport());

  return (
    <div class="mt-6 border-t border-(--color-outl-border) pt-1">
      <button
        type="button"
        disabled={busy()}
        onClick={() => void run()}
        class="flex min-h-11 w-full items-center gap-2 text-subheadline font-medium text-(--color-outl-accent) active:opacity-60 disabled:opacity-50"
      >
        <DownloadIcon />
        <span class="flex-1 text-left">{busy() ? "Exporting…" : "Export as Markdown"}</span>
        <ChevronRightIcon />
      </button>
      <Show when={report()}>
        {(r) => (
          <p class="pb-2 text-caption1 text-(--color-outl-fg-dim)" role="status">
            {exportDoneText(r())} <code class="break-all">{r().dir}</code>
          </p>
        )}
      </Show>
      <Show when={error()}>
        <p class="pb-2 text-caption1 text-(--color-outl-warn)" role="alert">
          {error()}
        </p>
      </Show>
    </div>
  );
}
