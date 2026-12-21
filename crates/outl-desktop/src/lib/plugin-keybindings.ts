import { MOD_ALT, MOD_CTRL, MOD_META, MOD_SHIFT, type PluginKeybinding } from "./api";

/**
 * A plugin's bare chord would swallow typing: `Space`, `e` and `Shift+e`
 * are what the user writes. Only a chord that starts with Ctrl, Alt or Cmd
 * (or a function key F1 to F12) may be bound, so a plugin can never eat
 * normal typing. The rest are dropped with a warning naming the plugin.
 */
export function vetPluginKeybindings(
  list: readonly PluginKeybinding[],
  warn: (message: string) => void = (m) => console.warn(m),
): PluginKeybinding[] {
  return list.filter((kb) => {
    const first = kb.chord[0];
    const bound =
      first !== undefined &&
      ((first.mods & (MOD_CTRL | MOD_ALT | MOD_META)) !== 0 ||
        (first.key.kind === "Function" && first.key.value >= 1 && first.key.value <= 12));
    if (!bound) {
      warn(
        `plugin ${kb.plugin_id}: keybinding ${describeFirstChord(first)} ignored, needs Ctrl, Alt or Cmd`,
      );
    }
    return bound;
  });
}

function describeFirstChord(first: PluginKeybinding["chord"][number] | undefined): string {
  if (!first) return "(empty)";
  const { key } = first;
  const name =
    key.kind === "Char" ? key.value : key.kind === "Function" ? `F${key.value}` : key.kind;
  return first.mods & MOD_SHIFT ? `Shift+${name}` : name;
}
