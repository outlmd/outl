/**
 * Everything the plugin host needs once the workspace is open and the app is
 * in the foreground: tell it the foreground state and look for plugin
 * updates. Returns the uninstall.
 */
import { installPluginUpdateCheck } from "@outl/shared/plugins";

import { installPluginForeground } from "./plugin-foreground";

export function installPluginStartup(): () => void {
  const stopForeground = installPluginForeground();
  const stopUpdateCheck = installPluginUpdateCheck();
  return () => {
    stopForeground();
    stopUpdateCheck();
  };
}
