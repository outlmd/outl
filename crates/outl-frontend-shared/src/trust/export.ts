/**
 * The plain Markdown export as a small state machine plus its one
 * sentence, so the desktop's `<ExportCard />` and the phone's compact
 * export row cannot say different things about the same report.
 */

import { createSignal, type Accessor } from "solid-js";

import type { ExportReport } from "../api/trust";

export interface ExportAction {
  busy: Accessor<boolean>;
  report: Accessor<ExportReport | null>;
  error: Accessor<string | null>;
  /** Runs the export; a second tap while one is running does nothing. */
  run: () => Promise<void>;
}

export function createExportAction(onExport: () => Promise<ExportReport>): ExportAction {
  const [busy, setBusy] = createSignal(false);
  const [report, setReport] = createSignal<ExportReport | null>(null);
  const [error, setError] = createSignal<string | null>(null);

  const run = async () => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      setReport(await onExport());
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return { busy, report, error, run };
}

/** "2 pages and 1 attachment copied to"; the client renders the folder after it. */
export function exportDoneText(r: ExportReport): string {
  const pages = `${r.pages} ${r.pages === 1 ? "page" : "pages"}`;
  const assets = r.assets ? ` and ${r.assets} ${r.assets === 1 ? "attachment" : "attachments"}` : "";
  return `${pages}${assets} copied to`;
}
