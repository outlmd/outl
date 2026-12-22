/**
 * Plugin host + marketplace wrappers.
 *
 * Split out of `commands.ts` under the file-size ratchet. Both halves
 * talk to the same dedicated plugin thread on the Rust side (the Boa
 * host is `!Send`), so they belong together and apart from everything
 * else. Re-exported from `commands.ts`, which stays the import path
 * every client uses.
 */

import { invoke } from "@tauri-apps/api/core";

import { matchesQuery, searchQuery } from "../search";

import type {
  PluginCommand,
  PluginRunReply,
  PluginSettingsField,
  PluginSyncHooksReply,
  PluginToolbarButton,
  PluginTransformer,
  PluginTransformResult,
  PluginUpdateOutcome,
  RegistryItem,
} from "./types";
import type { PluginPageCommandReply, PluginPageViewDto } from "./plugins";

// ── Plugin host ─────────────────────────────────────────────────────
// Both GUI clients register identical `plugin_list` / `plugin_run` /
// `plugin_sync_hooks` / `plugin_toolbar` / `plugin_transformers` /
// `plugin_transform` commands (thin shims over `PluginService` — the
// Boa host is `!Send`, so it runs on a dedicated thread), so the
// wrappers live here once. The desktop-only `plugin_keybindings`
// stays in `outl-desktop/src/lib/api.ts` (mobile has no chord surface).

/**
 * List every command contributed by a loaded plugin. Empty until the
 * workspace opens and plugins load (best-effort — never throws on an
 * empty or failed host).
 */
export function pluginList(): Promise<PluginCommand[]> {
  return invoke<PluginCommand[]>("plugin_list");
}

/**
 * Run a plugin command. Pass the currently-open page id so the reply
 * carries its refreshed `PageView` — the plugin thread re-projects
 * every page's `.md` before returning (a plugin can move blocks across
 * pages).
 */
export function pluginRun(
  pluginId: string,
  commandId: string,
  pageId: string | null,
): Promise<PluginRunReply> {
  return invoke<PluginRunReply>("plugin_run", {
    pluginId,
    commandId,
    pageId,
  });
}

/**
 * Fire the plugins' `onOp` hook sweep after a user mutation. The
 * reply's `view` is the refreshed `PageView` of `pageId` **only** when
 * a hook actually mutated the workspace (absent otherwise, so the
 * caller skips a needless render); `views` carries any `ui-render`
 * HTML the hooks emitted (the confetti path — present even when
 * nothing was re-rendered). Best-effort — a host with no op-hook
 * plugins is a cheap no-op.
 */
export function pluginSyncHooks(
  pageId: string | null,
): Promise<PluginSyncHooksReply> {
  return invoke<PluginSyncHooksReply>("plugin_sync_hooks", { pageId });
}

/**
 * List every toolbar button a loaded plugin contributes to the client
 * chrome — one button per entry (glyph = `icon`, tooltip = `title`,
 * click / tap = {@link pluginRun}). Empty until plugins load
 * (best-effort — never throws).
 */
export function pluginToolbar(): Promise<PluginToolbarButton[]> {
  return invoke<PluginToolbarButton[]>("plugin_toolbar");
}

/**
 * List every content transformer a loaded plugin declared. Load once
 * per workspace open and match each code fence's language against the
 * result. Empty until plugins load (best-effort — never throws).
 */
export function pluginTransformers(): Promise<PluginTransformer[]> {
  return invoke<PluginTransformer[]>("plugin_transformers");
}

/**
 * Run a content transformer for `lang` against a fence `input` (its
 * body). Read-only: never mutates the workspace. Resolves to `null`
 * when the transformer declined or no plugin owns `lang`, otherwise
 * the `{ kind, content }` descriptor. Cache the result by
 * `(blockId, body)` — re-run only when the body changes (see
 * `@outl/shared/plugins/transformer-registry`).
 */
export function pluginTransform(
  pluginId: string,
  lang: string,
  input: string,
): Promise<PluginTransformResult | null> {
  return invoke<PluginTransformResult | null>("plugin_transform", {
    pluginId,
    lang,
    input,
  });
}

/**
 * Ask the plugins whether one draws the page `slug`. Resolves to `null`
 * when none does (the common case: the caller keeps the outline).
 */
export function pluginPageView(slug: string): Promise<PluginPageViewDto | null> {
  return invoke<PluginPageViewDto | null>("plugin_page_view", { slug });
}

/**
 * Run `command` of plugin `pluginId` on behalf of its page view. `argsJson`
 * is the JSON text of the arguments object. The reply carries the run
 * outcome and the refreshed view.
 */
export function pluginPageCommand(
  pluginId: string,
  slug: string,
  command: string,
  argsJson: string,
): Promise<PluginPageCommandReply> {
  return invoke<PluginPageCommandReply>("plugin_page_command", {
    pluginId,
    slug,
    command,
    argsJson,
  });
}

// ── Plugin marketplace ──────────────────────────────────────────────
// Both GUI clients register identical `plugin_registry_list` /
// `plugin_install_official` / `plugin_set_enabled` / `plugin_uninstall`
// commands on their src-tauri side, so the wrappers live here once.

/** Fetch the marketplace: the official registry crossed with the lockfile. */
export function pluginRegistryList(): Promise<RegistryItem[]> {
  return invoke<RegistryItem[]>("plugin_registry_list");
}

/** Tap-to-install an official plugin by id; resolves to its display name. */
export function pluginInstallOfficial(id: string): Promise<string> {
  return invoke<string>("plugin_install_official", { id });
}

/**
 * Ask the backend to check for plugin updates in the background (the
 * workspace opened or changed). The answer arrives on the `plugin-updates`
 * event. Rejects when no workspace is open.
 */
export function pluginUpdatesRecheck(): Promise<void> {
  return invoke<void>("plugin_updates_recheck");
}

/** Whether this device applies plugin updates on its own (off by default). */
export function pluginAutoUpdateGet(): Promise<boolean> {
  return invoke<boolean>("plugin_auto_update_get");
}

/**
 * Turn automatic plugin updates on or off for this device. Turning them on
 * applies pending updates that ask for no new permissions.
 */
export function pluginAutoUpdateSet(enabled: boolean): Promise<void> {
  return invoke<void>("plugin_auto_update_set", { enabled });
}

/**
 * Update an installed plugin in place (config and secrets stay). The first
 * call passes `approved: []`; on `needs_approval` call again with exactly the
 * permissions the user was shown, and only after an explicit yes.
 */
export function pluginUpdate(id: string, approved: string[]): Promise<PluginUpdateOutcome> {
  return invoke<PluginUpdateOutcome>("plugin_update", { id, approved });
}

/** Enable / disable an installed plugin. */
export function pluginSetEnabled(id: string, enabled: boolean): Promise<void> {
  return invoke<void>("plugin_set_enabled", { id, enabled });
}

/**
 * Lift the pause this device put on a plugin that kept being stopped or
 * crashing, and load it again. Rejects, with the reason, while the run that
 * hung has not ended: restart outl first.
 */
export function pluginResume(id: string): Promise<void> {
  return invoke<void>("plugin_resume", { id });
}

/** Uninstall a plugin; resolves `true` if anything was removed. */
export function pluginUninstall(id: string): Promise<boolean> {
  return invoke<boolean>("plugin_uninstall", { id });
}

/**
 * Describe a plugin's settings form: every config/secret field with its type,
 * current value, and — for secrets — whether it is set (never the value).
 * Empty when the plugin declares no config schema.
 */
export function pluginSettingsDescribe(
  pluginId: string,
): Promise<PluginSettingsField[]> {
  return invoke<PluginSettingsField[]>("plugin_settings_describe", { pluginId });
}

/**
 * Set a plaintext config field. The host coerces the string to the field's
 * schema type and reloads the plugin so the change is live. Rejects secret
 * fields — use {@link pluginSecretSet}.
 */
export function pluginConfigSet(
  pluginId: string,
  key: string,
  value: string,
): Promise<void> {
  return invoke<void>("plugin_config_set", { pluginId, key, value });
}

/** Store a secret field's value in the OS keychain (never on disk). */
export function pluginSecretSet(
  pluginId: string,
  key: string,
  value: string,
): Promise<void> {
  return invoke<void>("plugin_secret_set", { pluginId, key, value });
}

/** Delete a secret field's value from the keychain (idempotent). */
export function pluginSecretRemove(pluginId: string, key: string): Promise<void> {
  return invoke<void>("plugin_secret_remove", { pluginId, key });
}

/**
 * Filter marketplace rows by a query: every word must appear (any order,
 * case-insensitive) in the id, name, description, category or a capability.
 * Empty query returns every item. The CLI's `outl plugin search` also reads
 * keywords, which are not on the wire DTO.
 * Pure: both the desktop modal and the mobile sheet derive their list from
 * it, so the match rule stays in one place.
 */
export function filterRegistryItems(
  items: readonly RegistryItem[],
  query: string,
): RegistryItem[] {
  const q = searchQuery(query);
  if (!q) return [...items];
  return items.filter((i) =>
    matchesQuery(q, [i.id, i.name, i.description, i.category ?? "", ...i.capabilities]),
  );
}

/**
 * Why a marketplace row cannot be installed on this outl, or `null` when it
 * can. An installed row is never blocked: the user already has it, and the
 * manage controls (enable, remove) must keep working.
 */
export function registryInstallBlocked(item: RegistryItem): string | null {
  if (item.installed || item.compatible !== false) return null;
  return item.incompatible_reason ?? "unknown requirement";
}

/**
 * The update a marketplace row offers, or `null` when it is not installed or
 * has none. `blocked` is why this outl cannot run it (the row then shows a
 * line instead of a button).
 */
export function registryUpdate(item: RegistryItem): { version: string; blocked: string | null } | null {
  if (!item.installed || !item.update) return null;
  const blocked = item.compatible !== false ? null : (item.incompatible_reason ?? "unknown requirement");
  return { version: item.update, blocked };
}

/** Whether a row offers an update the user can apply now. */
export function hasActionableUpdate(item: RegistryItem): boolean {
  return registryUpdate(item)?.blocked === null;
}

/**
 * Rows for the marketplace list. With no query, rows with an update that can
 * be applied come first (stable: the rest keep the registry order); a search
 * keeps the match order.
 */
export function browseRegistryItems(items: readonly RegistryItem[], query: string): RegistryItem[] {
  const rows = filterRegistryItems(items, query);
  if (searchQuery(query)) return rows;
  return [...rows.filter(hasActionableUpdate), ...rows.filter((i) => !hasActionableUpdate(i))];
}
