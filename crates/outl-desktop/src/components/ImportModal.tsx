import { For, Match, Show, Switch, createSignal } from "solid-js";
import { open as openDialog } from "@tauri-apps/plugin-dialog";

import {
  IMPORT_FORMATS,
  destinationAllows,
  destinationProblem,
  importDryRun,
  importRun,
  type ImportOutcome,
  type ImportPreview,
} from "../lib/import";
import { ModalCard } from "./ModalCard";

type Step = "select" | "preview" | "running" | "done";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

const secondary =
  "rounded bg-(--color-outl-fg)/15 px-3 py-1 text-chrome-secondary font-medium active:bg-(--color-outl-fg)/25 disabled:opacity-50";
const primary =
  "rounded bg-(--color-outl-accent) px-4 py-1.5 text-chrome font-medium text-(--color-outl-accent-fg) hover:opacity-90 disabled:opacity-50";

/**
 * The guided import: pick a source, preview what it holds, import it into
 * an empty folder, then open the result.
 *
 * Every verdict comes from the backend (`import_dry_run` / `import_run`):
 * format detection and the "is this folder safe to write into" guard live
 * in `outl-import`, so this component only shows them. There is no way to
 * force an import over content: a refused folder means picking another.
 * Props are read through the getter, never destructured.
 */
export function ImportModal(props: {
  /** Pre-filled destination: the open workspace, or empty on first run. */
  initialDestination?: string;
  onClose: () => void;
  /** The user chose "Open workspace"; the host switches to `path`. */
  onOpened: (path: string) => void | Promise<void>;
}) {
  const [step, setStep] = createSignal<Step>("select");
  const [source, setSource] = createSignal("");
  const [format, setFormat] = createSignal("auto");
  const [destination, setDestination] = createSignal(props.initialDestination ?? "");
  const [preview, setPreview] = createSignal<ImportPreview | null>(null);
  const [outcome, setOutcome] = createSignal<ImportOutcome | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);

  async function pick(directory: boolean): Promise<string | null> {
    try {
      const picked = await openDialog(
        directory
          ? { directory: true, multiple: false }
          : { multiple: false, filters: [{ name: "Roam / Logseq DB", extensions: ["json", "edn"] }] },
      );
      return typeof picked === "string" && picked ? picked : null;
    } catch (e) {
      setError(message(e));
      return null;
    }
  }

  async function chooseSource(directory: boolean) {
    const picked = await pick(directory);
    if (picked) {
      setSource(picked);
      setError(null);
    }
  }

  async function runPreview() {
    setError(null);
    setBusy(true);
    try {
      setPreview(await importDryRun(source(), format(), destination() || undefined));
      setStep("preview");
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  }

  async function chooseDestination() {
    const picked = await pick(true);
    if (!picked) return;
    setDestination(picked);
    if (step() === "preview") await runPreview();
  }

  async function runImport() {
    const p = preview();
    if (!p) return;
    setError(null);
    setStep("running");
    try {
      setOutcome(await importRun(source(), p.formatId, destination()));
      setStep("done");
    } catch (e) {
      setError(message(e));
      setStep("preview");
    }
  }

  async function openWorkspace() {
    const o = outcome();
    if (!o) return;
    setBusy(true);
    try {
      await props.onOpened(o.destinationPath);
      props.onClose();
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  }

  const canPreview = () => !!source() && !!destination() && !busy();
  const allowed = () => {
    const p = preview();
    return !!p && destinationAllows(p.destination);
  };

  return (
    <ModalCard open={true} label="Import notes" onClose={() => step() !== "running" && props.onClose()}>
      <div class="flex flex-col gap-4 p-5 text-chrome">
        <h2 class="text-base font-semibold">Import notes</h2>

        <Switch>
          <Match when={step() === "select"}>
            <div class="flex flex-col gap-3">
              <div>
                <div class="font-medium">Source</div>
                <div class="mt-1 flex items-center gap-2">
                  <div
                    data-testid="import-source"
                    class="min-w-0 flex-1 truncate rounded bg-(--color-outl-fg)/5 px-2 py-1 font-mono text-chrome-secondary opacity-70"
                  >
                    {source() || "(none)"}
                  </div>
                  <button type="button" class={secondary} onClick={() => void chooseSource(true)}>
                    Choose folder…
                  </button>
                  <button type="button" class={secondary} onClick={() => void chooseSource(false)}>
                    Choose file…
                  </button>
                </div>
                <div class="mt-1 text-chrome-secondary opacity-50">
                  A folder for Logseq, Obsidian or Markdown. A file for a Roam .json backup or a Logseq DB .edn export.
                </div>
              </div>

              <label class="flex items-center justify-between gap-4">
                <span class="font-medium">Format</span>
                <select
                  aria-label="Format"
                  value={format()}
                  onChange={(e) => setFormat(e.currentTarget.value)}
                  class="rounded border border-(--color-outl-fg)/15 bg-(--color-outl-fg)/5 px-2 py-1 outline-none"
                >
                  <For each={IMPORT_FORMATS}>{(f) => <option value={f.key}>{f.label}</option>}</For>
                </select>
              </label>
              <Show when={format() === "auto"}>
                <div class="text-chrome-secondary opacity-50">
                  A plain folder of .md files is never auto-detected: pick "Markdown folder".
                </div>
              </Show>

              <div>
                <div class="font-medium">Import into</div>
                <div class="mt-1 flex items-center gap-2">
                  <div
                    data-testid="import-destination"
                    class="min-w-0 flex-1 truncate rounded bg-(--color-outl-fg)/5 px-2 py-1 font-mono text-chrome-secondary opacity-70"
                  >
                    {destination() || "(none)"}
                  </div>
                  <button type="button" class={secondary} onClick={() => void chooseDestination()}>
                    Choose folder…
                  </button>
                </div>
                <div class="mt-1 text-chrome-secondary opacity-50">
                  Must be an empty folder: an import never overwrites existing notes.
                </div>
              </div>
            </div>
          </Match>

          <Match when={step() === "preview" && preview()}>
            {(p) => (
              <div class="flex flex-col gap-3">
                <div>
                  Detected <span class="font-medium">{p().formatLabel}</span>
                </div>
                <dl class="grid grid-cols-3 gap-2" data-testid="import-stats">
                  <Stat label="Pages" value={p().pages} />
                  <Stat label="Journals" value={p().journals} />
                  <Stat label="Blocks" value={p().blocks} />
                  <Stat label="Block refs" value={p().refsResolved} />
                  <Stat label="Embeds" value={p().embedsResolved} />
                  <Stat label="Assets" value={p().assetsCopied} />
                </dl>
                <Show when={!allowed()}>
                  <div
                    role="alert"
                    class="flex items-center justify-between gap-3 rounded bg-(--color-outl-destructive)/15 px-3 py-2 text-(--color-outl-destructive)"
                  >
                    <span>
                      {destinationProblem(p().destination) ?? "This folder cannot be imported into."}
                    </span>
                    <button type="button" class={secondary} onClick={() => void chooseDestination()}>
                      Choose folder…
                    </button>
                  </div>
                </Show>
                <Show when={p().warningCount > 0}>
                  <div>
                    <div class="font-medium">Warnings ({p().warningCount})</div>
                    <ul class="mt-1 max-h-40 space-y-1 overflow-y-auto rounded bg-(--color-outl-fg)/5 p-2 text-chrome-secondary">
                      <For each={p().warnings}>{(w) => <li>{w}</li>}</For>
                    </ul>
                  </div>
                </Show>
              </div>
            )}
          </Match>

          <Match when={step() === "running"}>
            <div class="flex items-center gap-3 py-6 opacity-70">
              <div class="h-4 w-4 animate-spin rounded-full border-2 border-(--color-outl-fg)/30 border-t-(--color-outl-fg)/70" />
              <span>Importing…</span>
            </div>
          </Match>

          <Match when={step() === "done" && outcome()}>
            {(o) => (
              <div class="flex flex-col gap-2">
                <div class="font-medium">Import finished</div>
                <div>
                  {o().summary.pages} pages and {o().summary.journals} journals ({o().summary.blocks} blocks) imported
                  from {o().summary.formatLabel}.
                </div>
                <Show when={o().reconciliation}>
                  {(r) => (
                    <div class="text-chrome-secondary opacity-70">
                      {r().landed_blocks} blocks landed in the workspace
                      <Show when={r().blocks_unaccounted > 0}>
                        {" "}
                        ({r().blocks_unaccounted} unaccounted for, see warnings)
                      </Show>
                      .
                    </div>
                  )}
                </Show>
                <Show when={o().summary.warningCount > 0}>
                  <ul class="max-h-40 space-y-1 overflow-y-auto rounded bg-(--color-outl-fg)/5 p-2 text-chrome-secondary">
                    <For each={o().summary.warnings}>{(w) => <li>{w}</li>}</For>
                  </ul>
                </Show>
              </div>
            )}
          </Match>
        </Switch>

        <Show when={error()}>
          <div
            role="alert"
            class="rounded bg-(--color-outl-destructive)/15 px-3 py-2 text-(--color-outl-destructive)"
          >
            {error()}
          </div>
        </Show>

        <div class="flex justify-end gap-2">
          <Show when={step() === "select"}>
            <button type="button" class={secondary} onClick={() => props.onClose()}>
              Cancel
            </button>
            <button type="button" class={primary} disabled={!canPreview()} onClick={() => void runPreview()}>
              {busy() ? "Reading…" : "Preview import"}
            </button>
          </Show>
          <Show when={step() === "preview"}>
            <button type="button" class={secondary} onClick={() => setStep("select")}>
              Back
            </button>
            <button type="button" class={primary} disabled={!allowed()} onClick={() => void runImport()}>
              Import
            </button>
          </Show>
          <Show when={step() === "done"}>
            <button type="button" class={primary} disabled={busy()} onClick={() => void openWorkspace()}>
              Open workspace
            </button>
          </Show>
        </div>
      </div>
    </ModalCard>
  );
}

function Stat(props: { label: string; value: number }) {
  return (
    <div class="rounded bg-(--color-outl-fg)/5 px-3 py-2">
      <dt class="text-chrome-secondary opacity-60">{props.label}</dt>
      <dd class="text-base font-semibold">{props.value}</dd>
    </div>
  );
}
