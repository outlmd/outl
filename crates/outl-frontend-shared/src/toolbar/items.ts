/**
 * What each context's row holds, resolved from the stored state, plus
 * the edits Settings makes to it. Pinned slots are never part of these
 * lists: the bar renders them around the result. Mirrored by
 * `OutlKit/Toolbar/ToolbarConfig.swift`.
 */
import {
  CONTEXT_DEFAULTS,
  MIDDLE_ORDER,
  PINNED_FIRST,
  PINNED_LAST,
  TOOLBAR_META,
  type ToolbarAction,
  type ToolbarContext,
} from "./actions";
import {
  readConfigFromStore,
  writeConfigToStore,
  type ToolbarConfigV1,
  type ToolbarContextConfig,
} from "./config";
import {
  isOrderLocked,
  lockOrderInStore,
  readLockedOrderFromStore,
} from "./lock";
import {
  clearCountsInStore,
  isToolbarAction,
  orderedMiddleActions,
  readCountsFromStore,
  type ToolbarCounts,
} from "./mfu";

export type ParsedItemId =
  | { kind: "builtin"; action: ToolbarAction }
  | { kind: "command"; action: string }
  | { kind: "plugin"; pluginId: string; commandId: string };

export const commandItemId = (action: string): string => `cmd:${action}`;

export const pluginItemId = (pluginId: string, commandId: string): string =>
  `plugin:${pluginId}:${commandId}`;

/** `null` for an id this build cannot read. Neither plugin nor command
 *  ids may contain a colon, so the first two split a plugin id. */
export function parseItemId(id: string): ParsedItemId | null {
  if (isToolbarAction(id)) return { kind: "builtin", action: id };
  const [prefix, first, ...rest] = id.split(":");
  if (prefix === "cmd" && first && rest.length === 0) return { kind: "command", action: first };
  const commandId = rest.join(":");
  if (prefix === "plugin" && first && commandId) {
    return { kind: "plugin", pluginId: first, commandId };
  }
  return null;
}

/** A command available right now, built by the client. */
export interface ToolbarCommandDescriptor {
  /** `cmd:<MobileAction>` or `plugin:<pluginId>:<commandId>`. */
  id: string;
  label: string;
  /** Client-defined icon name. Absent means the generic glyph. */
  icon?: string;
  keywords?: readonly string[];
}

export interface ToolbarEntry {
  id: string;
  kind: "builtin" | "command";
  label: string;
  /** False for a stored command nothing currently provides. */
  available: boolean;
  hidden: boolean;
}

/** One read of the stored state. The bar takes it once per editing
 *  session, which is what keeps a row from shuffling under the thumb. */
export interface ToolbarSnapshot {
  counts: ToolbarCounts;
  locked: ToolbarAction[] | null;
  config: ToolbarConfigV1;
}

export function readSnapshotFromStore(): ToolbarSnapshot {
  return {
    counts: readCountsFromStore(),
    locked: readLockedOrderFromStore(),
    config: readConfigFromStore(),
  };
}

const isPinned = (id: string): boolean => id === PINNED_FIRST || id === PINNED_LAST;

function orderedIds(context: ToolbarContext, snapshot: ToolbarSnapshot): string[] {
  const entry = snapshot.config.contexts[context];
  const mfu = context === "text" ? orderedMiddleActions(snapshot.counts) : null;
  if (!entry) {
    if (context !== "text") return [...CONTEXT_DEFAULTS[context]];
    return snapshot.locked ? [...snapshot.locked] : (mfu as string[]);
  }
  const stored = entry.order.filter((id) => !isPinned(id));
  const missing = CONTEXT_DEFAULTS[context].filter((a) => !stored.includes(a));
  const order = [...stored, ...missing];
  if (!mfu || snapshot.locked) return order;
  // Unlocked text: usage still orders the built-ins.
  const custom = order.filter((id) => !(MIDDLE_ORDER as readonly string[]).includes(id));
  return [...mfu, ...custom];
}

/** Every button configured for `context`, hidden and unavailable ones
 *  included. What Settings lists. */
export function listContextEntries(
  context: ToolbarContext,
  snapshot: ToolbarSnapshot,
  commands: readonly ToolbarCommandDescriptor[],
): ToolbarEntry[] {
  const hidden = new Set(snapshot.config.contexts[context]?.hidden);
  const byId = new Map(commands.map((c) => [c.id, c]));
  const entries: ToolbarEntry[] = [];
  for (const id of orderedIds(context, snapshot)) {
    const parsed = parseItemId(id);
    if (!parsed) continue;
    if (parsed.kind === "builtin") {
      const label = TOOLBAR_META[parsed.action].label;
      entries.push({ id, kind: "builtin", label, available: true, hidden: hidden.has(id) });
    } else {
      const command = byId.get(id);
      entries.push({
        id,
        kind: "command",
        label:
          command?.label.trim() ||
          (parsed.kind === "plugin" ? parsed.commandId : parsed.action),
        available: command !== undefined,
        hidden: hidden.has(id),
      });
    }
  }
  return entries;
}

/** The middle of the row to render for `context`. */
export function resolveContextItems(
  context: ToolbarContext,
  snapshot: ToolbarSnapshot,
  commands: readonly ToolbarCommandDescriptor[],
): ToolbarEntry[] {
  return listContextEntries(context, snapshot, commands).filter((e) => e.available && !e.hidden);
}

/** All three rows at once. */
export function resolveToolbarConfig(
  snapshot: ToolbarSnapshot,
  commands: readonly ToolbarCommandDescriptor[],
): Record<ToolbarContext, ToolbarEntry[]> {
  return {
    text: resolveContextItems("text", snapshot, commands),
    code: resolveContextItems("code", snapshot, commands),
    table: resolveContextItems("table", snapshot, commands),
  };
}

// ── Edits (Settings) ─────────────────────────────────────────────────

/** Apply `change` to a context's entry, creating it from what is on
 *  screen when the context was never customized. */
function editEntry(
  context: ToolbarContext,
  change: (entry: ToolbarContextConfig) => ToolbarContextConfig,
): void {
  const snapshot = readSnapshotFromStore();
  const { config } = snapshot;
  const entry = config.contexts[context] ?? {
    order: orderedIds(context, snapshot),
    hidden: [],
  };
  config.contexts[context] = change(entry);
  writeConfigToStore(config);
}

/** `order`, then whatever the old entry held that `order` does not name. */
const keepingUnknown = (order: readonly string[], old: readonly string[]): string[] => [
  ...order,
  ...old.filter((id) => !order.includes(id)),
];

/** Reordering is a decision about position, so on `text` it locks. */
export function reorderInStore(context: ToolbarContext, order: readonly string[]): void {
  editEntry(context, (e) => ({ ...e, order: keepingUnknown(order, e.order) }));
  if (context === "text") lockOrderInStore(order.filter(isToolbarAction));
}

/** Freeze the text row as `order` (the ids on screen). */
export function lockTextOrderInStore(order: readonly string[]): void {
  if (readConfigFromStore().contexts.text) reorderInStore("text", order);
  else lockOrderInStore(order.filter(isToolbarAction));
}

export function setHiddenInStore(context: ToolbarContext, id: string, hidden: boolean): void {
  if (isPinned(id)) return;
  editEntry(context, (e) => ({
    ...e,
    hidden: hidden ? [...new Set([...e.hidden, id])] : e.hidden.filter((h) => h !== id),
  }));
}

export function addCommandInStore(context: ToolbarContext, id: string): void {
  editEntry(context, (e) => ({
    order: e.order.includes(id) ? e.order : [...e.order, id],
    hidden: e.hidden.filter((h) => h !== id),
  }));
}

export function removeCommandInStore(context: ToolbarContext, id: string): void {
  editEntry(context, (e) => ({
    order: e.order.filter((o) => o !== id),
    hidden: e.hidden.filter((h) => h !== id),
  }));
}

/** Back to the shipped row. On `text` usage counts restart too, and a
 *  locked row stays locked, on the default order. */
export function restoreDefaultInStore(context: ToolbarContext): void {
  const config = readConfigFromStore();
  delete config.contexts[context];
  writeConfigToStore(config);
  if (context !== "text") return;
  clearCountsInStore();
  if (isOrderLocked()) lockOrderInStore(MIDDLE_ORDER);
}
