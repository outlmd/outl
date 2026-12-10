# Deep links (`outl://`)

One scheme, one parser in `outl-actions`, and one wiring section per client.
The contract below is the part users and integrators care about; the wiring sections are what a contributor needs before touching a handler.

---

## The contract

External launchers open a client at a specific page or daily note through an `outl://` URL.
The Raycast extension's "Enter → open in app" is the first consumer; links shared into the mobile app are the second.
You can also write one yourself, in a shell alias, an Alfred workflow, a calendar event or a note in another app.

The scheme is tiny and identical on every platform:

| URL | Opens |
|---|---|
| `outl://daily/today` | today's journal |
| `outl://daily/2026-06-25` | the daily for that ISO date |
| `outl://page/<slug>` | the page (slug may nest: `outl://page/ai-agent/learning`) |
| `outl://capture` | the quick capture box over today's journal. Nothing is written until you submit a line |
| `outl://daily/<date or today>?append=…&key=…` | asks whether to add the block the link carries to that day. Nothing is written until you press Add. See [Adding a block to a day](#adding-a-block-to-a-day-append) |

The `<slug>` is the file name without `.md`, the form [`[[Page Name]]` folds to](concepts.md#slugs): `[[São Paulo]]` is `outl://page/sao-paulo`.
A trailing slash is ignored.
Anything else (another scheme, an unknown kind, a date that is not `YYYY-MM-DD`, a slug with `..` in it) is logged and ignored.
The app does not crash and does not create a stray page.

**An unknown slug creates the page.**
`outl://page/new-idea` opens an empty `new-idea` page, the same as following a `[[new-idea]]` link to a page that does not exist yet.
A link in a web page can therefore add an empty page to your graph.
Those links carry no content and no secret, so the worst outcome is clutter.
The one form that does carry content, `?append=`, never writes without a yes (see below).

## Try it

```sh
open "outl://daily/today"          # macOS
xdg-open "outl://page/inbox"       # Linux
start "" "outl://capture"          # Windows (cmd)
```

| Client | Opens deep links |
|---|---|
| **Desktop** | Yes, on macOS, Linux and Windows. A running instance is focused rather than started twice |
| **Mobile (iOS, Android)** | Yes. A link tapped anywhere on the phone opens the app on the target |
| **TUI, CLI** | No. A terminal has no URL handler. `outl page get <slug>` and `outl daily today` are the equivalents |

On macOS the scheme is registered by the installed app bundle, so a build you ran from source with `cargo tauri dev` does not answer `open "outl://…"`.
Install the release app and open it once.

> **Not the same as MCP resource URIs.**
> `outl mcp serve` also names resources `outl://workspace/info`, `outl://daily/today` and `outl://page/<slug>`.
> Those are read by an agent over MCP and return a page rendered as markdown.
> They never go through a client window.
> See [MCP](mcp.md).

## Adding a block to a day (`?append=`)

```text
outl://daily/<YYYY-MM-DD or today>?append=<markdown>&key=<id>&source=<app>
```

Another app can **propose** a block for a day.
The first consumer is a calendar app's "Notes in outl" action: one block for the meeting, the title as the text and each participant as a child `[[@Name]]`.

The link only proposes.
Any web page or app can open an `outl://` URL, so a link can never write on its own: the client shows what it would add and who asks, and **nothing reaches your journal until you press Add**.

### Parameters

| Parameter | Required | Rule |
|---|---|---|
| date (in the path) | yes | `today`, or a zero-padded `YYYY-MM-DD` that is a real day, in the years 1900 to 2999. `2026-1-5` is rejected |
| `append` | yes | The block as outl markdown, percent-encoded. Decoded it must be UTF-8, not blank after trimming, and at most 8 KiB (8,192 bytes) |
| `key` | yes, with `append` | The sender's stable id for this block, 1 to 128 characters of `A-Za-z0-9._:@\|-` after decoding. `<iCalUID>\|<epoch>` fits |
| `source` | no | Who sends it, 1 to 32 characters of `a-z0-9-`. Shown in the question; absent it reads "unknown app". An invalid one rejects the link |

Other rules:

- The whole URL is at most 16 KiB, checked before anything is decoded.
  Only a `daily` link that carries a query is measured; every other link is untouched.
  A very long URL may be cut earlier by an OS or a launcher.
  That is outside our control and not verified on iOS or Android.
- Unknown parameters are ignored.
  A repeated `append`, `key` or `source` rejects the link.
  Parameter names may themselves be percent-encoded.
- A `daily` link with a query but no `append` is rejected exactly as it always was.
  `page` and `capture` links never take `append`: a query there stays part of their payload and behaves as before.
- Plain `outl://daily/today` and `outl://daily/<date>` are unchanged, and the 1900 to 2999 range applies only to a link with `append`.
- Every rejection is logged at `warn` without the URL and ignored: no crash, no dialog, no page.

### Encoding

The text is **outl markdown**: bullets, a newline as `%0A`, two spaces of indent per child level.
It is parsed by the same code a paste uses, so `[[@Ana]]`, `key:: value` properties and nesting behave as they do when you paste the text.

Decoding is strict RFC 3986: `%XX` with two hex digits, either case, and nothing else.

- **`+` stays a literal plus, not a space.**
  Send a space as `%20`.
  `C++` arrives as `C++`.
- **A raw `#` rejects the link.**
  It would start a URL fragment and silently cut the text, so send `#` as `%23` (a tag like `#fup` is `%23fup`).
- Encode the whole value, `/` and `&` included.

```sh
python3 -c 'import urllib.parse as u; print(u.quote("- Weekly sync\n  - [[@Ana]]", safe=""))'
# -%20Weekly%20sync%0A%20%20-%20%5B%5B%40Ana%5D%5D
```

`safe=""` is what keeps `+` and `/` encoded.
In JavaScript, `encodeURIComponent("- Weekly sync\n  - [[@Ana]]")` produces the same string.
Build the `key` and `source` values the same way.

### What you see

The client asks before anything is written:

- Title: **Add to Thursday, 10 December 2026?**
- Message: "calblend wants to add this to your journal:", or "unknown app wants to add this to your journal:" when the link names no source.
- The exact markdown, as plain text.
  It is never rendered, so nothing in it is a link you can follow or an image that loads.
- Buttons: **Add** and **Cancel**.
  Cancel writes nothing and leaves you where you were.

The wording has one owner, `linkAppendCopy` in `@outl/shared`, so both clients say the same thing.

A `today` link is pinned to the day it was first reviewed, so a dialog left open past midnight still adds to the day it named.
A second link while a dialog is open **replaces** the first one: the first dialog's Add then answers "This link expired, open it again."
That is intentional, so there is never more than one proposal alive.

The backend, not the webview, holds the proposal.
It parks the parsed link under a one-time nonce and the webview receives only that nonce, never the markdown.
Three commands take the nonce and nothing else (status, confirm, cancel), so there is no command through which a frontend can supply content to write.
Confirm takes the proposal before it writes, so a double tap cannot add twice.
The commands are described in [`outl-tauri-shared/CLAUDE.md`](../crates/outl-tauri-shared/CLAUDE.md#a-link-that-proposes-a-block).

### Where it lands

On Add, the markdown becomes the **last root blocks** of that day's journal, written in one batch through the op log.
The journal is created if it does not exist.
If a journal template applies, its blocks come first and the link's blocks follow.
The `.md` is never edited by hand: it is re-projected from the op log like after any other change.
Then the client opens the day and focuses the new root block.

### Opening it twice

A `(source, key)` pair adds its block **once**.

- **Added and still there** (even if you moved it to another page): no dialog and nothing is written.
  The client opens the page the block lives on and focuses it.
- **Added, then deleted**: nothing is re-created.
  The client opens the day and shows a notice that the link was already added on that day and deleted since, and that Trash can restore it.
- **Never added**: the dialog above.

`source` namespaces `key`, so two apps may both use a key like `1`.

The key is not stored anywhere.
The first block's id is derived from `(source, key)`, every child's id from its parent's id and position, and any further top-level block's id from the first.
The `.md` and the sidecar therefore stay plain (no `id::`, no hidden property), and "was this added" is a constant-time lookup.
Two devices that both apply the same link derive the same ids and converge on one block, not two.
The decision and the rejected alternative (a hidden block property) are in [`outl-actions/CLAUDE.md`](../crates/outl-actions/CLAUDE.md#a-block-a-deep-link-proposes-link_append).

**Known edge.**
The block's text is a per-device edit, so two devices that confirm the same link while both are offline can merge into doubled text.
The structure converges, the text may not.
The capture inbox has the same shape.

### Try it

```sh
# macOS
open "outl://daily/2026-12-10?append=-%20Weekly%20sync%0A%20%20-%20%5B%5B%40Ana%5D%5D%0A%20%20-%20%5B%5B%40Bruno%5D%5D&key=uid%7C1767225600&source=calblend"
# Linux
xdg-open "outl://daily/today?append=-%20Call%20the%20bank&key=bank-1"
# Windows (cmd)
start "" "outl://daily/today?append=-%20Call%20the%20bank&key=bank-1"
```

Run the first one twice: the second time there is no dialog and the app opens the block it added.
Change the `key` to add another.

### Platform notes

The Tauri deep-link plugin reports a link differently per platform.
On macOS, iOS and Android it emits an event each time the scheme is opened while the app runs, and `get_current` returns the URL the app was launched with.
On Windows and Linux the OS starts a new instance with the URL as a single command-line argument, and the single-instance plugin (its `deep-link` feature, already enabled on the desktop) forwards it to the running one.
Either way the URL has to fit what the OS hands over.

---

## Troubleshooting

| You see | Why | Fix |
|---|---|---|
| Nothing happens on click | The app is not installed, or another app claimed `outl://` and the OS shows a chooser | Pick outl in the chooser, or remove the other app's handler |
| The wrong page opens | The slug differs from the title: the URL takes the slug | Open the page and read its file name, or use `outl page list` |
| An empty page appears | The slug did not exist | Expected, see above. Delete the page or fix the link |
| A date link does nothing | The date is not ISO | Write `outl://daily/2026-06-25`, not `outl://daily/25-06-2026` |
| An `?append=` link does nothing, no dialog | The link was rejected and logged at `warn` (the log names the reason, never the URL): no `key`, a repeated parameter, a raw `#`, bad `%` encoding, an `append` over 8 KiB, a date outside 1900 to 2999, a `source` or `key` outside its alphabet | Fix the link against [the parameter table](#parameters) and open it again |
| The dialog text stops early, or a `+` became a space or the other way round | A raw `#` starts a URL fragment and cuts the text, and `+` is a literal plus here, not a space | Send `#` as `%23` and spaces as `%20`: [Encoding](#encoding) |
| The dialog says "This link expired, open it again." | A newer link replaced this one, the link was already answered, or the app restarted | Open the link again |
| A link shows no dialog and opens a page | That `(source, key)` was already added and the block is still alive: the app opens the page it lives on | Expected, see [Opening it twice](#opening-it-twice) |
| A link shows "Already added from this link … then deleted" | The block was added and you deleted it since; the key is spent, so nothing is re-created | Restore it from Trash, or send a link with a new `key` |

## For integrators

Parsing lives in **one** place: `outl_actions::parse_deep_link` returns a `DeepLinkTarget` (`Today` / `Daily(date)` / `Page(slug)` / `Capture` / `DailyAppend(…)`).
The mapping from that target to the `{kind, …}` payload a client emits to its webview lives once too, in `outl_actions::deep_link_payload`.
Neither client builds a payload of its own, so a variant added to the parser cannot be handled on one client and forgotten on the other.
Each client's frontend maps a payload onto the same `open_*` command its UI already calls (`open_today_journal` / `open_journal_for` / `open_page_by_slug`) and focuses its window.
The parser never touches a `Workspace` — it is pure string → enum — so the desktop and mobile handlers cannot drift on the contract the way two hand-rolled URL parsers would.

`DailyAppend` is the one target that is not navigation.
`deep_link_payload` parks it in the host's `PendingLinkAppend` and emits `{kind:"daily-append", nonce}`, never the markdown.
The frontend hands the nonce to `runLinkAppend` (`@outl/shared/api/link-append-flow`), the one flow that asks, writes and navigates, and each client only maps its callbacks (the dialog, the navigation, the notices) onto its own chrome.
The write is `outl_actions::link_append`.

A malformed URL (wrong scheme, unknown kind, bad date, path-traversal slug, a bad `append` form) returns `DeepLinkError`; `deep_link_payload` logs it without the URL and returns nothing, and the client no-ops.
It must never crash the app or materialise a stray page.

Registration is per-client transport, not shared logic:
the desktop registers the scheme via `tauri-plugin-deep-link` (+ `tauri-plugin-single-instance` so the URL reaches an already-running instance on Linux/Windows);
iOS registers the same scheme by a hand-maintained `CFBundleURLTypes` entry in `gen/apple/outl-mobile_iOS/Info.plist` — *not* through plugin config, which for `deep-link` is desktop-only (see [Mobile wiring](#mobile-wiring-outl-mobile)).
Universal Links (`https://outl.app/…`) are a later addition — they need an Associated Domains entitlement and a hosted `apple-app-site-association`, so the custom scheme ships first.

---

## Desktop wiring (`outl-desktop`)

The desktop registers the `outl://` scheme so external launchers (the Raycast extension, shared links) jump straight to a page or daily note (issue #98).
The scheme contract and shared parser live in `outl-actions` — see [The contract](#the-contract) above — so handlers can't drift.

Wiring (the handler is `src-tauri/src/deep_link.rs`, registered from `lib.rs`):

- **Plugins.**
  `tauri-plugin-single-instance` is registered **first**.
  Its `deep-link` feature forwards an `outl://` URL opened while the app runs to the existing instance on Linux/Windows; the callback just focuses the `main` window.
  `tauri-plugin-deep-link` follows.
  The scheme is declared in `tauri.conf.json` (`plugins.deep-link.desktop.schemes`), granted via `deep-link:default` in `capabilities/default.json`.
- **Warm path** (`dispatch_deep_link`, fired by `on_open_url`) builds the payload with `outl_actions::deep_link_payload` — the one owner of both the parse and the mapping, this crate adds neither.
  It then **emits** `deep-link://navigate` with one of `{kind:"today"}` / `{kind:"daily",date}` / `{kind:"page",slug}` / `{kind:"capture"}` / `{kind:"daily-append",nonce}` and focuses the window.
  A malformed URL is logged at `warn` and ignored — never a crash, never a stray page.
- **Cold path** (a URL that *launched* the app) can't emit — the frontend listener isn't mounted yet.
  So `setup()` buffers the payload in a managed `PendingDeepLink(Mutex<Option<Value>>)` instead, and the `take_pending_deep_link` command drains it once on mount.
  Only the launch URL populates the buffer; the warm path never does, so a stale target can't replay on the next plain launch.
- **Frontend.**
  `AppShell` listens via `onDeepLinkNavigate` (`lib/events.ts`) for the warm path.
  On mount it calls `takePendingDeepLink()` (`lib/api.ts`) for the cold path — a buffered target wins over loading today's journal, which would otherwise race and overwrite it.
  Both map onto the same `openTodayJournal` / `openJournalFor` / `openPageBySlug` commands the picker already calls, then `applyView`.
  A `daily-append` payload goes to `runLinkAppend` instead, with the desktop's own confirm dialog as `ask`.
  The backend, not the frontend, owns parsing + window focus, and holds the proposal behind its nonce.

**Testing on macOS needs a bundled, installed app.**
macOS registers URL schemes only via LaunchServices from the bundle's `CFBundleURLTypes` (written by `tauri-plugin-deep-link` at `cargo tauri build`), so `cargo tauri dev` does **not** register `outl://`.
To test: `cargo tauri build`, copy the `.app` into `/Applications`, open it once so LaunchServices indexes it, then `open "outl://page/<slug>"`.
Linux/Windows register at runtime (`register_all()` in `setup`), so dev mode works there.

---

## Mobile wiring (`outl-mobile`)

The mobile app registers the `outl://` scheme so links shared into it (or the Raycast extension on the same Mac, once Handoff is in play) open a specific page or daily note (issue #98).
The scheme contract and the shared parser live in `outl-actions` — see [The contract](#the-contract) above — so the mobile and desktop handlers can't drift.

Wiring:

- **Plugin.**
  `tauri-plugin-deep-link` is registered in `lib.rs`'s builder.
  No single-instance plugin — iOS is single-instance by construction, so the OS routes the URL to the running app.
- **Scheme registration is the iOS `Info.plist`, not config.**
  Tauri's `plugins.deep-link.desktop.schemes` key is desktop-only.
  For an iOS **custom scheme** the `CFBundleURLTypes` entry is added directly to `gen/apple/outl-mobile_iOS/Info.plist`, alongside the existing `UIBackgroundModes` / iCloud keys this project already hand-maintains there.
  Universal Links (`https://outl.app/…`) would need the `mobile` config + Associated Domains + a hosted `apple-app-site-association` — a separate follow-up.
- **Warm path** (`dispatch_deep_link`, on `on_open_url`) mirrors desktop: build the payload via `outl_actions::deep_link_payload`, emit `deep-link://navigate` (`today` / `daily` / `page` / `capture` / `daily-append`), focus the window.
  A malformed URL is logged at `warn` and ignored.
- **Cold path** (a URL that *launched* the app) buffers the payload in a managed `PendingDeepLink(Mutex<Option<Value>>)` during `setup()`, because the frontend listener isn't up yet.
  The `take_pending_deep_link` command drains it once `Journal` mounts.
  Same shape as the desktop buffer; only the launch URL populates it.
- **Frontend.**
  `Journal.tsx` registers `listenForDeepLink()` in `onMount` (warm) and, right after `loadTodayWithRetry`, drains `take_pending_deep_link` (cold).
  Both call the shared `navigateDeepLink` helper, which maps onto the same `openTodayJournal` / `openJournalFor` / `openPageBySlug` commands the ref-tap path uses, then `applyView`.
  The warm listener skips while a block is being edited (`editingId()` guard) so it never resets the textarea mid-edit.
  The cold drain runs after the workspace is open, so it overrides today's journal with the launch target.
  A `daily-append` payload goes to `runLinkAppend` on both paths, with the mobile app's own confirm sheet as `ask`.

**Validation needs a device build.**
The Rust side is `cargo check`-clean, but scheme registration + OS routing only exercise on a real device / simulator build (`cargo tauri ios dev`), same constraint as `BGTaskScheduler` / `NSMetadataQuery`.
Don't mark the mobile half "verified" from a host `cargo check` alone.

### Android registration

Android is the third place the scheme is spelled, and it is neither config nor a plist: it is an `intent-filter` on `MainActivity` in `gen/android/app/src/main/AndroidManifest.xml`.

```xml
<intent-filter>
  <action android:name="android.intent.action.VIEW" />
  <category android:name="android.intent.category.DEFAULT" />
  <category android:name="android.intent.category.BROWSABLE" />
  <data android:scheme="outl" />
</intent-filter>
```

Two things follow from it:

- **The capture widget and the quick settings tile depend on it.**
  Both write nothing; they fire `outl://capture` through `startActivity`, so without the filter they open nothing at all.
  That is also why they could ship before the inbox existed (RFC 0363 step 1).
- **`BROWSABLE` means a web page can reach it.**
  A tapped `outl://page/<slug>` link resolves through the same `parse_deep_link`, and an unknown slug **creates** the page (`open_or_create_by_name`), so a link can add an attacker-named page to the graph.
  The same goes for an `?append=` link, which can only propose: it shows the dialog and writes after you press Add.
  The category is kept for parity with iOS, where Safari reaches a registered custom scheme the same way, rather than because the widget or tile need it — they are in-process.
  If that exposure is ever unwanted, drop `BROWSABLE` first: the widget and tile keep working.

`android:scheme="outl"` has no host or path restriction, so every target in [The contract](#the-contract) resolves, `outl://capture` included.
Android does not guarantee scheme uniqueness — another installed app can claim `outl://` and show a chooser — but `outl://capture` carries no secret and no content, so the worst case is the capture sheet not opening.
An `?append=` link does carry the text it proposes, so an app that claims the scheme would receive that text instead of outl; put nothing in an append link you would not hand to whatever app handles `outl://`.
