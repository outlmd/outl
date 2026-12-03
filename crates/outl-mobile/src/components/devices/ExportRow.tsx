/** A quiet footer row: copy the workspace out as plain Markdown. */

import { Show, createSignal } from "solid-js";

import type { ExportReport } from "@outl/shared/api/trust";

import { ChevronRightIcon, DownloadIcon } from "./icons";

export function ExportRow(props: { onExport: () => Promise<ExportReport> }) {
  const [busy, setBusy] = createSignal(false);
  const [report, setReport] = createSignal<ExportReport | null>(null);
  const [error, setError] = createSignal<string | null>(null);

  const run = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      setReport(await props.onExport());
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="mt-6 border-t border-(--color-outl-border) pt-1">
      <button
        type="button"
        disabled={busy()}
        onClick={() => void run()}
        class="flex min-h-11 w-full items-center gap-2 text-[15px] font-medium text-(--color-outl-accent) active:opacity-60 disabled:opacity-50"
      >
        <DownloadIcon />
        <span class="flex-1 text-left">{busy() ? "Exporting…" : "Export as Markdown"}</span>
        <ChevronRightIcon />
      </button>
      <Show when={report()}>
        {(r) => (
          <p class="pb-2 text-[12px] text-(--color-outl-fg-dim)" role="status">
            {r().pages} {r().pages === 1 ? "page" : "pages"}
            {r().assets ? ` and ${r().assets} attachments` : ""} copied to{" "}
            <code class="break-all">{r().dir}</code>
          </p>
        )}
      </Show>
      <Show when={error()}>
        <p class="pb-2 text-[12px] text-(--color-outl-warn)" role="alert">
          {error()}
        </p>
      </Show>
    </div>
  );
}
