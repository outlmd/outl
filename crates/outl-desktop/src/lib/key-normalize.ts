/** The fields read here; lets callers (and tests) pass a plain object. */
export type KeyLike = Pick<KeyboardEvent, "key"> &
  Partial<Pick<KeyboardEvent, "code" | "keyCode">>;

/**
 * Key-name normalization for the desktop webview.
 *
 * On Linux, GTK delivers Shift+Tab as the keyval `GDK_KEY_ISO_Left_Tab`.
 * WebKitGTK's `WebKeyboardEvent::keyValueStringForGdkKeyval`
 * (`Source/WebKit/Shared/gtk/WebKeyboardEventGtk.cpp`) maps only
 * `GDK_KEY_Tab` and `GDK_KEY_KP_Tab` to `"Tab"`, so the DOM event reads
 * `{ key: "Unidentified", code: "Tab", keyCode: 9, shiftKey: true }`.
 * The same file still maps `ISO_Left_Tab` to `VK_TAB`, and `code` comes
 * from the hardware keycode, which is why those two survive.
 *
 * Every Tab check goes through here; matching `e.key === "Tab"` directly
 * silently drops Shift+Tab on Linux. Events that report a real key are
 * returned unchanged.
 */
export function normalizedKey(e: KeyLike): string {
  if (e.key !== "Unidentified") return e.key;
  if (e.code === "Tab") return "Tab";
  if (!e.code && e.keyCode === 9) return "Tab";
  return e.key;
}

/** True for Tab, including the WebKitGTK Shift+Tab shape. Modifiers are
 *  not looked at; each caller keeps its own modifier rules. */
export function isTabKey(e: KeyLike): boolean {
  return normalizedKey(e) === "Tab";
}
