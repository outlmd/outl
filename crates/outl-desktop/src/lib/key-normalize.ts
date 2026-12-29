/** The fields read here; lets callers (and tests) pass a plain object. */
export type KeyLike = Pick<KeyboardEvent, "key"> &
  Partial<Pick<KeyboardEvent, "code" | "keyCode" | "shiftKey" | "getModifierState">>;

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

/** One typed letter of a script other than Latin. Marks count too: Thai
 *  and Devanagari vowels have keys of their own. */
const NON_LATIN_LETTER = /^(?:(?!\p{Script=Latin})[\p{L}\p{M}])+$/u;

/**
 * The key a chord is matched on (issue #628).
 *
 * The catalog names its letters in Latin, so on a Cyrillic, Greek or
 * Hebrew layout `d` arrives as `в`, `δ` or `ג` and matches nothing. Such
 * a letter is read from its place on the keyboard instead. `[` and `]`
 * are too, because those layouts put letters on them.
 *
 * Everything else keeps `e.key`: a Latin layout that moves letters
 * (AZERTY, Dvorak) means the letter it prints, and a symbol such as `:`
 * or `/` is wherever the layout has it. AltGr is typing, never a chord.
 */
export function shortcutKey(e: KeyLike): string {
  const key = normalizedKey(e);
  if (!NON_LATIN_LETTER.test(key) || e.getModifierState?.("AltGraph")) return key;
  const letter = /^Key([A-Z])$/.exec(e.code ?? "")?.[1];
  if (letter) return letter.toLowerCase();
  if (e.code === "BracketLeft" && !e.shiftKey) return "[";
  if (e.code === "BracketRight" && !e.shiftKey) return "]";
  return key;
}

/** True for Tab, including the WebKitGTK Shift+Tab shape. Modifiers are
 *  not looked at; each caller keeps its own modifier rules. */
export function isTabKey(e: KeyLike): boolean {
  return normalizedKey(e) === "Tab";
}
