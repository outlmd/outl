# Capture from your phone without opening outl

The cost of a thought is the time between having it and seeing it written down.
On a phone, launching an app sits in the middle of that.
These gestures add a line to today's journal without making you wait for outl.

Pick the one that matches how you already use your phone:

| You want | iPhone and iPad | Android |
|---|---|---|
| One tap from the Home Screen | Widget | Widget |
| One tap from the Lock Screen | Lock Screen widget | Quick settings tile |
| One tap from Control Center | **Quick Add** control (iOS 18 and later) | Quick settings tile |
| Type a line without leaving another app | Shortcut: "Add to today" | Not available |
| Send text or a link from another app | Share sheet | Share sheet |
| Say it | Siri: "Add to today in outl" | Not available |

Back in the app, the same job is the `+` in the middle of the bottom bar, see [the phone guide](mobile.md#the-screen).

---

## What each gesture does

There are two kinds, and the difference decides what you see.

**Opens the capture sheet.**
The Home Screen widget, the Lock Screen widget, the Control Center control and the Android tile open outl straight onto a small sheet over today's journal, with the keyboard already up.
They write nothing themselves.
Type the line, press Return, and it is in the journal.
The sheet stays open after each line, so several thoughts in a row cost one gesture each.
Tap **Done** to close it.

**Saves a line without opening outl.**
The share sheet and the "Add to today" Shortcut write the line to a small inbox on the phone and say **"Saved, opens in outl."**
The line is not in your journal yet.
outl moves it in the next time it opens or comes back to the foreground.

That wording is the real state, and it is deliberate.
The line is safe on this phone, but it is not yet in the journal and not yet on your other devices.

---

## iPhone and iPad

### Home Screen or Lock Screen widget

1. Touch and hold the Home Screen, tap **+**, search for **outl**, choose **Add to today**.
2. For the Lock Screen: touch and hold the Lock Screen, tap **Customize**, then **Lock Screen**, and add the **Add to today** widget in the circular or rectangular slot.

A tap opens outl on the capture sheet.
The Home Screen widget comes in the small size, the Lock Screen widget in the circular and rectangular sizes.

### Control Center, iOS 18 and later

1. Open Control Center, tap **+** at the top left, choose **Add a Control**.
2. Pick **Quick Add** under outl.

One tap opens outl on the capture sheet.
The same control can sit on the Lock Screen or be assigned to the Action button.
Older iOS versions do not show it.

### The "Add to today" Shortcut

This is the one that works with outl closed.
It asks **"What should go in today's journal?"**, saves your answer to the inbox, and replies "Saved, opens in outl."

- **Siri:** say "Add to today in outl" or "Add a line to outl".
- **Action button:** Settings → Action Button → Shortcut → choose **Add to today**.
- **Back Tap or the Shortcuts app:** add the **Add to today** action from outl to any Shortcut or automation.

### Share sheet

In any app, tap **Share**, choose **outl**.
It accepts text and one web link.
A multi-line selection is joined into one line with spaces, because a capture is always a single block.

---

## Android

### Home screen widget

Touch and hold the home screen, open **Widgets**, find **outl**, drag the **Add to today** widget out.
A tap opens outl on the capture sheet.

### Quick settings tile

Swipe down twice to open quick settings, tap the pencil (edit), and drag the **Add to today** tile into the active area.
A tap opens outl on the capture sheet.
The exact gesture for editing tiles differs a little between Android versions and phone makers.

### Share sheet

In any app, tap **Share**, choose **outl**.
It accepts plain text.
It saves the line and shows **"Saved, opens in outl."**, or **"Nothing to save."** when what you shared was empty.

---

## Where the line lands

- **One line, one block.**
  Newlines in what you send are collapsed to spaces.
- **At the end of the journal for the day you captured it**, not the day outl drained it.
  A line you saved at 23:58 and outl picked up at 00:10 goes into the 23:58 journal, even if that creates a past day's page.
- **In the order you captured them.**
  Against what you typed in outl itself, order follows when outl picked each one up.
- **Never twice.**
  If outl is interrupted while moving a capture in, the next launch finishes it onto the same block.
- **It is an ordinary block afterwards.**
  It syncs, you can undo it, and it carries its capture time.

On iOS outl picks a share-sheet or Shortcut capture up about a second after you save it, when the app is already on screen.
Otherwise it happens on launch and on every return to the foreground.

---

## If nothing shows up

| What you see | Why, and what to do |
|---|---|
| The widget or control opens outl but no sheet appears | They open it through the `outl://capture` link. Open an issue with your OS version and which entry point you used. |
| "Saved, opens in outl." but the line is not in the journal | Open outl. Captures wait on this phone until the app opens. They are not synced from the inbox. |
| A line is missing after you opened outl | A file outl could not read stays in the inbox, and the app reports the count when it drains. Open an issue with the message. |
| Siri does not know "Add to today" | Say the phrase exactly: "Add to today in outl" or "Add a line to outl". Or run it from the Shortcuts app. |

More in [mobile-troubleshooting.md](mobile-troubleshooting.md).

---

## Same idea on desktop and in a terminal

`outl capture "your line"` writes to the same kind of inbox and lands the next time a client opens that workspace.
See [cli.md → Capture](cli.md#capture).
Per-client coverage is the `CaptureOutsideTheApp` row in [`client-parity.md`](client-parity.md), and the design is [RFC 0363](rfcs/0363-ios-quick-capture.md).

---

## The capture file format

Each capture is one `<ULID>.json` file in the inbox: `text`, `captured_at_ms` and `source`.
Two optional keys exist for links saved to read later:

| Key | When it is present | Meaning |
|---|---|---|
| `kind` | only `"read-later"` | A link a client may fetch before it lands. Absent means a plain line capture. |
| `url` | only with `kind: "read-later"` | The `http` / `https` link. |

**Compatibility rule: `text` always holds the line the capture becomes.**
A file with no `kind` is a line.
A read-later file is written with `text` equal to `url`, so a reader that does not know `kind` ignores both keys and lands the link as an ordinary journal line.
A line capture is written without either key, byte-identical to the format before they existed, and the Swift writer needs no change.

---

## Read-later links

A read-later capture is a link saved so that outl can fetch and file the article, not only note the address.
Today one thing writes it: `outl capture --read <url>` ([cli.md → Capture](cli.md#capture)).
Neither share sheet saves a read-later link yet: both write the line format, so a link shared from them lands as a plain journal line, exactly as before.
Android writes through Rust (`outl_actions::capture`), so adding the option there is one call to `write_read_later`; iOS writes the record from Swift.

What happens to a read-later record depends on the client that drains it:

- **A plugin that handles read-later is installed** (capability `capture:read-later`): the client leaves the file where it is and fetches the page in the background.
  It hands the extracted article to the plugin and deletes the file only after the plugin's writes landed.
  Nothing waits on the network at launch.
- **No such plugin, or the plugin's hook failed:** the link lands as the journal line it was always going to be (`text` is the URL), and the file is deleted.
- **A client that does not know the keys** lands the same line, because `text` always holds it.

A **"Read later" option in the iOS share extension** is a follow-up.
It needs a choice in the share sheet (line or link to read later) and the Swift writer to add the two optional keys, and the share extension has no options UI today.
Android uses the Rust writer, so it needs the choice and nothing else.
The record is already compatible: `CaptureInbox.swift` ignores keys it does not know, and a line capture stays byte-identical.
Per-capability detail is in [Plugins → What read-later fetches](plugins.md#what-read-later-fetches), and the reasoning in [RFC 0723](rfcs/0723-plugin-api-1-1.md).
