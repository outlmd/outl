import type { PluginCommand } from "@outl/shared/api/types";
import { pluginList } from "@outl/shared/api/commands";

/**
 * The plugin rows of the `/` menu. Asking the plugin host can be slow or never
 * answer, so the menu reads `rows()` and never waits: it is empty until the
 * list arrives, and `onArrive` tells the open popup to add them.
 */
export function createPluginRows(onArrive: () => void) {
  let rows: PluginCommand[] = [];
  let asked = false;
  return {
    rows: () => rows,
    /** Ask once. A host that was not ready is asked again by the next call. */
    ask() {
      if (asked) return;
      asked = true;
      void pluginList().then(
        (list) => {
          rows = list;
          if (list.length > 0) onArrive();
        },
        () => {
          asked = false;
        },
      );
    },
  };
}
