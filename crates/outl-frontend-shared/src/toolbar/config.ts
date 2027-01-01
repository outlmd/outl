/**
 * Per-device toolbar layout: which buttons each context shows, in which
 * order. UI state in `localStorage`, never synced. The iOS bar reads the
 * same blob (`OutlKit/Toolbar/ToolbarConfig.swift`).
 *
 * Ids the running build does not know, and commands of plugins that are
 * not installed right now, are kept by every edit so they come back.
 */
import { TOOLBAR_CONTEXTS, type ToolbarContext } from "./actions";
import { safeGet, safeSet } from "./storage";

export const CONFIG_STORAGE_KEY = "outl.toolbar.config.v1";

export interface ToolbarContextConfig {
  order: string[];
  hidden: string[];
}

export interface ToolbarConfigV1 {
  version: 1;
  contexts: Partial<Record<ToolbarContext, ToolbarContextConfig>>;
}

const emptyConfig = (): ToolbarConfigV1 => ({ version: 1, contexts: {} });

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

const ids = (value: unknown[]): string[] => [
  ...new Set(value.filter((v): v is string => typeof v === "string")),
];

/** Never throws: anything unreadable yields the empty config, and a
 *  malformed context is dropped on its own. */
export function parseConfig(raw: string | null): ToolbarConfigV1 {
  const config = emptyConfig();
  if (!raw) return config;
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return config;
  }
  if (!isRecord(parsed) || parsed.version !== 1 || !isRecord(parsed.contexts)) return config;
  for (const context of TOOLBAR_CONTEXTS) {
    const entry = parsed.contexts[context];
    if (!isRecord(entry) || !Array.isArray(entry.order) || !Array.isArray(entry.hidden)) {
      continue;
    }
    config.contexts[context] = { order: ids(entry.order), hidden: ids(entry.hidden) };
  }
  return config;
}

export function readConfigFromStore(): ToolbarConfigV1 {
  return parseConfig(safeGet(CONFIG_STORAGE_KEY));
}

export function writeConfigToStore(config: ToolbarConfigV1): void {
  safeSet(CONFIG_STORAGE_KEY, JSON.stringify(config));
}
