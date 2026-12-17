/**
 * Guided import: the typed wrappers over `import_dry_run` / `import_run`,
 * plus the one signal that says whether the dialog is open.
 *
 * Every door (File → Import…, the palette action, Settings, the first-run
 * screen) calls `openImport()`, and `<App />` is the only place that
 * renders the dialog, so the doors cannot disagree about what opens.
 *
 * The shapes mirror `outl_import::preview` (camelCase, serde-tagged
 * enum); `outl-import` pins the Rust side.
 */
import { invoke } from "@tauri-apps/api/core";
import { createSignal } from "solid-js";

import { setWorkspace } from "./api";
import { resetPageState } from "./switch-workspace";

/** Is the destination safe to import into? Mirrors `DestinationStatus`. */
export type DestinationStatus =
  | { kind: "notChecked" }
  | { kind: "empty" }
  | { kind: "resumesUnfinished" }
  | { kind: "occupied"; message: string }
  | { kind: "foreign"; message: string }
  | { kind: "invalid"; message: string };

export interface ImportPreview {
  formatId: string;
  formatLabel: string;
  pages: number;
  journals: number;
  blocks: number;
  sourceBlocks: number;
  sourceBlocksMeasured: boolean;
  refsResolved: number;
  refsUnresolved: number;
  embedsResolved: number;
  assetsCopied: number;
  assetsMissing: number;
  assetsRemoteKept: number;
  warnings: string[];
  warningCount: number;
  skippedCount: number;
  destination: DestinationStatus;
}

export interface ImportReconciliation {
  emitted_pages: number;
  emitted_blocks: number;
  landed_blocks: number;
  blocks_unaccounted: number;
  pages_unaccounted: number;
}

export interface ImportOutcome {
  summary: ImportPreview;
  reconciliation: ImportReconciliation | null;
  destinationPath: string;
}

/** The format choices, in the order the dropdown lists them. */
export const IMPORT_FORMATS: ReadonlyArray<{ key: string; label: string }> = [
  { key: "auto", label: "Auto-detect" },
  { key: "roam", label: "Roam Research" },
  { key: "logseq", label: "Logseq" },
  { key: "logseq-db", label: "Logseq DB" },
  { key: "obsidian", label: "Obsidian" },
  { key: "markdown", label: "Markdown folder" },
];

export function importDryRun(
  sourcePath: string,
  format: string,
  destinationPath?: string,
): Promise<ImportPreview> {
  return invoke<ImportPreview>("import_dry_run", {
    sourcePath,
    format,
    destinationPath: destinationPath || null,
  });
}

export function importRun(
  sourcePath: string,
  format: string,
  destinationPath: string,
): Promise<ImportOutcome> {
  return invoke<ImportOutcome>("import_run", { sourcePath, format, destinationPath });
}

/** Whether the destination verdict lets the import go ahead. */
export function destinationAllows(status: DestinationStatus): boolean {
  return status.kind === "empty" || status.kind === "resumesUnfinished";
}

/** The sentence for a refused destination, or `null` when it is fine. */
export function destinationProblem(status: DestinationStatus): string | null {
  return "message" in status ? status.message : null;
}

const [open, setOpen] = createSignal(false);

export const importOpen = open;
export const openImport = () => setOpen(true);
export const closeImport = () => setOpen(false);

/**
 * Switch to the workspace an import just filled and forget the page of
 * the one we left. The host reloads its own gate afterwards, which is
 * what moves a first-run user past onboarding.
 */
export async function openImportedWorkspace(path: string): Promise<void> {
  await setWorkspace(path);
  resetPageState();
}
