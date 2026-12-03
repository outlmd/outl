/**
 * Haptic feedback through `tauri-plugin-haptics`: a real
 * `UIImpactFeedbackGenerator` / `UINotificationFeedbackGenerator` /
 * `UISelectionFeedbackGenerator` on iOS, a distinct waveform per style on
 * Android. The Web Vibration API this replaced does nothing in WKWebView,
 * so every `haptic()` was silent on the iPhone.
 *
 * Fire-and-forget: a tap handler never waits on the bridge, and a failed
 * call is dropped, because a missing buzz is not worth an error toast.
 * Outside Tauri (the browser, Vitest) it is a no-op.
 */

import { isTauri } from "@tauri-apps/api/core";
import {
  impactFeedback,
  notificationFeedback,
  selectionFeedback,
} from "@tauri-apps/plugin-haptics";

export type HapticStyle =
  | "light"
  | "medium"
  | "heavy"
  | "success"
  | "warning"
  | "selection";

function fire(style: HapticStyle): Promise<unknown> {
  switch (style) {
    case "light":
    case "medium":
    case "heavy":
      return impactFeedback(style);
    case "success":
    case "warning":
      return notificationFeedback(style);
    case "selection":
      return selectionFeedback();
  }
}

export function haptic(style: HapticStyle = "light"): void {
  if (!isTauri()) return;
  try {
    void fire(style).catch(() => {});
  } catch {
    // best effort: a bridge that throws synchronously is as silent as one that rejects
  }
}
