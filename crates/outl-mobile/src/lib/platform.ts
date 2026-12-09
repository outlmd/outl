import { platform } from "@tauri-apps/plugin-os";

/** Whether this build runs on Android. The web keyboard accessory bar
 *  mounts only here; iOS keeps its native `OutlToolbarView` until the web
 *  bar is device-validated. `platform()` throws in a plain-browser dev
 *  server (no Tauri), so default to false there. */
export function detectAndroid(): boolean {
  try {
    return platform() === "android";
  } catch {
    return false;
  }
}

/** Whether this build runs on iOS. Gates what only the iOS shell can do,
 *  such as the share sheet. `platform()` throws in a plain-browser dev
 *  server (no Tauri), so default to false there. */
export function detectIOS(): boolean {
  try {
    return platform() === "ios";
  } catch {
    return false;
  }
}
