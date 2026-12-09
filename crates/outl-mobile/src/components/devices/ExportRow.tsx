/**
 * A quiet footer row: copy the workspace out as plain Markdown. The states
 * and the report sentence are the shared ones `<ExportCard />` uses; only
 * the row's shape is the phone's.
 *
 * With `onShare` (iOS) a finished export opens the share sheet on its own and
 * the row keeps a button to open it again. The report then names the folder,
 * not its absolute path, which means nothing to someone about to hand the
 * folder to another app.
 */

import { createSignal, Show } from "solid-js";

import type { ExportReport } from "@outl/shared/api/trust";
import { createExportAction, exportDoneText } from "@outl/shared/trust";

import { ChevronRightIcon, DownloadIcon } from "./icons";

/** The last path segment, tolerating a trailing separator. */
function folderName(dir: string): string {
  return dir.split(/[\\/]/).filter(Boolean).pop() ?? dir;
}

export function ExportRow(props: {
  onExport: () => Promise<ExportReport>;
  onShare?: (dir: string) => Promise<void>;
}) {
  const [sharing, setSharing] = createSignal(false);
  const [shareError, setShareError] = createSignal<string | null>(null);

  // A cancelled sheet resolves like a shared one, so only a rejection is news.
  const share = async (dir: string) => {
    const onShare = props.onShare;
    if (!onShare || sharing()) return;
    setSharing(true);
    setShareError(null);
    try {
      await onShare(dir);
    } catch (e) {
      setShareError(e instanceof Error ? e.message : String(e));
    } finally {
      setSharing(false);
    }
  };

  const { busy, report, error, run } = createExportAction(async () => {
    const r = await props.onExport();
    setShareError(null);
    if (props.onShare) void share(r.dir);
    return r;
  });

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
          <>
            <p class="pb-2 text-caption1 text-(--color-outl-fg-dim)" role="status">
              {exportDoneText(r())}{" "}
              <code class="break-all">{props.onShare ? folderName(r().dir) : r().dir}</code>
            </p>
            <Show when={props.onShare}>
              <button
                type="button"
                disabled={sharing()}
                onClick={() => void share(r().dir)}
                class="flex min-h-11 w-full items-center text-subheadline font-medium text-(--color-outl-accent) active:opacity-60 disabled:opacity-50"
              >
                Share export
              </button>
              <Show when={shareError()}>
                <p class="pb-2 text-caption1 text-(--color-outl-fg-dim)" role="status">
                  {shareError()}
                </p>
              </Show>
            </Show>
          </>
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
