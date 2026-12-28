/**
 * Property keys and the config: the two places where a user's own words reach
 * the plugin.
 */

import type { PluginContext, Props } from "@outl/plugin-sdk";

export const K = {
  /** On a block: the Anki **note** id, never a card id. */
  ankiId: "anki-id",
  /** On a page: the deck of every card on it. */
  deck: "anki-deck",
  /** On a page: marks a template, whose blocks are not notes yet. */
  template: "template",
} as const;

/** Read one property, trimmed, matching the key without regard to case. */
export function prop(props: Props | undefined, key: string): string {
  for (const [k, value] of Object.entries(props ?? {})) {
    if (k.toLowerCase() === key) return value.trim();
  }
  return "";
}

/** Shape of this plugin's config, mirrored by `config.schema.json`. */
export interface Config {
  defaultDeck: string;
  basicNoteType: string;
  clozeNoteType: string;
}

/** Matches the schema defaults: the host hands back only what the user set. */
export const DEFAULT_CONFIG: Config = {
  defaultDeck: "outl",
  basicNoteType: "Basic",
  clozeNoteType: "Cloze",
};

/** The user's config over the defaults. It is `null` in dev mode, and a blank value means unset. */
export function readConfig(ctx: Pick<PluginContext, "config">): Config {
  const raw = ctx.config.get<Partial<Record<keyof Config, unknown>> | null>();
  const text = (key: keyof Config): string => {
    const value = raw?.[key];
    return typeof value === "string" && value.trim() !== ""
      ? value.trim()
      : DEFAULT_CONFIG[key];
  };
  return {
    defaultDeck: text("defaultDeck"),
    basicNoteType: text("basicNoteType"),
    clozeNoteType: text("clozeNoteType"),
  };
}
