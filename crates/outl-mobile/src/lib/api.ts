/**
 * Mobile-only Tauri command wrappers.
 *
 * Shared commands (navigation, mutations, paste, peers) live in
 * `@outl/shared/api/commands` — import those directly. This file is
 * reserved for commands the **mobile** client adds on top: today, that's
 * the workspace-folder choice, which is deliberately client-specific
 * (desktop picks a folder via `tauri-plugin-dialog`; mobile keeps notes in
 * its local folder, synced by iroh — see `src-tauri/src/workspace_picker.rs`).
 *
 * Per `@outl/shared/CLAUDE.md`, workspace picking is exactly the kind of
 * client-coupled command that stays in the client's own `lib/api.ts`.
 */

import { invoke } from "@tauri-apps/api/core";

/**
 * Persist `path` as the workspace folder and ask the app to reopen against
 * it. The reopen is boot-read (the backend emits
 * `workspace-reopen-required`; the next launch picks up the new path), so
 * callers should treat a successful `setWorkspace` as "the choice is saved"
 * rather than "the workspace is live this instant".
 *
 * No caller wires this today — the arbitrary-folder native picker is
 * deferred (`workspace_picker.rs`). It's the entry point that picker will
 * use once it can hand back a security-scoped path.
 */
export function setWorkspace(path: string): Promise<void> {
  return invoke<void>("set_workspace", { path });
}

/** `[editor] diagrams` from the shared config. `"pele"` or `"off"`. */
export function getEditorDiagrams(): Promise<string> {
  return invoke<string>("get_editor_diagrams");
}

/** Persist `[editor] diagrams`. Unknown values are stored as `"pele"`. */
export function setEditorDiagrams(diagrams: "pele" | "off"): Promise<void> {
  return invoke<void>("set_editor_diagrams", { diagrams });
}

/** `[calendar] journal_title_format`, raw as written. `""` is unset. */
export function getJournalTitleFormat(): Promise<string> {
  return invoke<string>("get_journal_title_format");
}

/**
 * Persist `[calendar] journal_title_format`. Resolves to the checked
 * pattern (`null` when cleared) and rejects with the reason when the
 * pattern does not validate. Named `save...` so it does not clash with the
 * display signal's `setJournalTitleFormat`.
 */
export function saveJournalTitleFormat(format: string): Promise<string | null> {
  return invoke<string | null>("set_journal_title_format", { format });
}

// The whole plugin surface lives in `@outl/shared`: DTOs
// (`PluginCommand`, `PluginToolbarButton`, `PluginRunReply`,
// `PluginSyncHooksReply`, `PluginTransformer`, `PluginTransformResult`)
// in `@outl/shared/api/types`, wrappers (`pluginList`, `pluginRun`,
// `pluginSyncHooks`, `pluginToolbar`, `pluginTransformers`,
// `pluginTransform`) plus the marketplace in `@outl/shared/api/commands`
// — both clients register identical commands.

// ── Properties (issue #13) ──────────────────────────────────────────
// `knownPropertyKeys` / `setPageProperty` live in
// `@outl/shared/api/commands` next to `setBlockProperty` — both GUI
// clients register the same commands, so the wrappers have one owner.
// Re-exported here (with the `PropertyKey` wire type) so existing
// imports from this module keep resolving.
export type { PropertyKey } from "@outl/shared/api/types";
export {
  knownPropertyKeys,
  setPageProperty,
} from "@outl/shared/api/commands";
