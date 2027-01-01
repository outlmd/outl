# Configuration

outl reads two TOML files at launch.
They are read in this order; the second can override fields from the first.

| Layer | Path | Scope | Written by |
|---|---|---|---|
| **Global** | `~/.config/outl/config.toml` | The user's machine, every workspace, every client | The desktop Settings modal and the mobile Settings sheet; you can also edit it by hand |
| **Per-workspace** | `<workspace>/.outl/config.toml` | One workspace only | `outl init` (seeds the legacy actor id); hand-edit for the rest |

The path layout is **XDG-style on every OS — including macOS**.
outl is keyboard-first and CLI-friendly; the macOS-native `~/Library/Application Support/…` location would split the TUI and desktop into two config files for no real benefit.

The reader for both files is the **`outl-config`** crate (`crates/outl-config/`).
TUI and desktop import the same module so a field can't drift between clients — extending the schema in one place lights up in both.

Keyboard toolbar customization on mobile is in neither file.
It is per-device UI state in the app's `localStorage` (`outl.toolbar.*`), so phone and tablet layouts do not sync.
See [`mobile-ux.md` → Keyboard accessory bar](mobile-ux.md#keyboard-accessory-bar-android-web-bar--ios-native-bar).

---

## Global config (`~/.config/outl/config.toml`)

Every field is optional; missing values fall back to the documented default.
A malformed file does not stop the app booting — it runs on defaults — but nothing will overwrite it either, and every client can say so.
See [Editing safely](#editing-safely).

```toml
# ~/.config/outl/config.toml — full example with every supported field

# Set by an external configuration manager (Nix / home-manager) that owns this
# file. When true, every client refuses to rewrite it — see "Managed config"
# below. Omit (the default) to let the clients persist their own settings.
managed = false

[workspace]
# Absolute path to the workspace the user last opened. The desktop
# writes this on every `set_workspace` call; the TUI / CLI read it
# when no `--workspace` flag and no positional path is given.
last = "/Users/me/iCloud/outl"

[theme]
# Palette preset names (`outl theme list`). A fresh config uses
# this light/dark pair; an older config with only `preset` keeps that
# preset on both sides.
preset = "outl-light"
preset_dark = "outl"
mode = "auto"

[editor]
# Vim-style modal bindings (Normal / Insert / Visual). Defaults to
# `true`. The desktop stores and shows the flag, but its key dispatcher
# does not read it yet; the TUI is vim-style by definition.
vim_mode = true

# Outline font size in pixels (desktop only — the TUI uses your
# terminal font).
font_size = 15

# Mermaid fences in the desktop and mobile apps.
# "pele" (default) draws them. "off" leaves the highlighted source.
# The TUI keeps the fence as source either way.
diagrams = "pele"

[calendar]
# Optional IANA timezone name for the journal date + status-line clock.
# Omit (the default) to use the operating system's local timezone.
# Set it when the OS clock runs in the wrong zone — containers and
# Chrome OS Crostini report UTC regardless of where you are (issue #107).
timezone = "Europe/London"


# Which day the mini-calendar grid and its weekday header start on.
# Omit (the default) and each surface keeps the day it has always drawn:
# Monday on the TUI and desktop (`Mo Tu We Th Fr Sa Su`), Sunday on the
# phone (iOS-style `Su Mo Tu We Th Fr Sa`). Set it to make all three agree.
week_start = "monday"

# How a journal's date is shown: journal titles and `[[2026-12-14]]` refs
# draw as this pattern. Omit (the default) and nothing changes on screen.
# Display only: the file stays `journals/YYYY-MM-DD.md` and the ref stays
# `[[YYYY-MM-DD]]`, so devices with different patterns stay in sync.
journal_title_format = "MMM do, yyyy"   # Dec 14th, 2026

[sync]
# Which transport moves the per-actor op log between devices.
#   "iroh" (default) — direct P2P over QUIC (hole punching + relay).
#   "file"           — iCloud Drive / shared filesystem. Zero infra opt-out.
# Missing [sync] falls back to "iroh" — P2P is outl's primary sync.
transport = "iroh"

# Optional relay URL for the "iroh" transport. Empty (or omitted)
# means use outl's default relay (relay.outl.app). Set to override with
# your own iroh-relay. Ignored by the "file" transport.
relay_url = ""

[display]
# Direction of the backlinks ("Linked from") list. "newest" (default)
# puts the most recently referenced page at the top; "oldest" flips
# it. Only the default: once any device flips the order, the workspace
# value wins and this key is ignored for that workspace.
backlinks_order = "newest"

[assets]
# Maximum size, in bytes, of a single uploaded file (`outl asset add`,
# the desktop/mobile "Attach file" action). 0 = unbounded. Default is
# 100 MiB. The `assets/` directory itself is fixed at
# `<workspace>/assets/` and is not configurable.
max_bytes = 104857600

[reminders]
# Whether this device turns `remind::` rules into OS notifications.
# On by default: writing `remind::` on a block is already the opt-in,
# and a device that never gets a rule never fires. Set false to keep
# the rules tracked and listed without ever being interrupted.
# Device-local — the rule itself and a snooze converge through the op
# log, this does not. See reminders.md.
enabled = true
# A fire landing inside this window is pushed to the window's end,
# never dropped. Omit (or leave empty) for no quiet hours. A window
# that wraps midnight is the normal case.
quiet_hours = "22:00-07:00"

[telemetry]
# Whether this device sends a crash report when outl panics. On by
# default: a reporter nobody turns on answers nothing, and the user
# this exists for is the one who hits a crash and never files an
# issue. What leaves the machine is an allowlist — client, version,
# OS, architecture, panic location and a scrubbed panic message.
# Never a workspace path, a page slug or block text. Set false to
# send nothing. Device-local, like every preference here, but for a
# different reason: consent belongs to you, not to the hardware.
enabled = true

[plugins]
# Apply a plugin update without a click. Off by default. Only an update
# that asks for no permission you have not already approved is applied;
# anything else waits for your click. Device-local: the lockfile syncs
# between devices, this does not.
auto_update = false
```

> **Why `[calendar] timezone` exists at all:** [RFC 0107](rfcs/0107-page-identity.md) — the journal's date decides its slug, so "what day is it" is an identity question, not a display preference.

### Managed config

The top-level `managed = true` directive tells outl that **something else owns this file** — in practice Nix / home-manager — and no client may rewrite it.

Without it, a declaratively-managed config breaks the moment a client persists anything.
Clients write `config.toml` by **atomic rename** (scratch file → rename), which replaces home-manager's **symlink** into the Nix store with a plain regular file.
The next `home-manager switch` then refuses: the managed target is now a regular file it can't override.
`managed = true` makes every `outl_config::save` a no-op, so the symlink survives every switch.

| Signal | Effect |
|---|---|
| `managed = true` in `config.toml` | Every client (`save`, `save_to` callers) skips rewriting the file. The home-manager module emits this key when `programs.outl.settings.managed` is true (its default). |
| `OUTL_CONFIG_MANAGED=1` (also `true`/`yes`/`on`) | Same effect, without editing the file — an escape hatch for a test or container, mirroring `OUTL_DEVICE_DIR`. |

Two consequences of a managed config, both intentional:

- **The desktop's Settings modal disables Save** and shows a notice — a change there would be silently discarded, since the write is refused server-side. Edit `programs.outl.settings` and rebuild instead. The theme picker still previews live.
- **`[workspace] last` stops following the user around.** The desktop can no longer persist the last-opened workspace. Pin it (`programs.outl.settings.workspace.last`) if you want the desktop to reopen a workspace on launch.

See [Nix & home-manager](nix.md#declarative-config) for the module wiring.

### Field reference

#### `[workspace]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `last` | absolute path | _none_ | desktop, TUI, CLI | Where the next `outl` (with no args) opens. The desktop persists this on every workspace switch. If the path no longer exists, every reader silently falls through to its next fallback (CLI: cwd; desktop: workspace picker). |

#### `[calendar]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `timezone` | IANA name | _none_ (OS local) | desktop, TUI, mobile, CLI | The zone the journal date and status-line clock resolve in. See [RFC 0107](rfcs/0107-page-identity.md). The desktop Settings modal (Journal & Calendar) edits it: a changed name that is not a known zone is refused on save, and the new zone applies the next time outl starts. |
| `week_start` | `"monday"` \| `"sunday"` | _unset_ (desktop/TUI Monday, mobile Sunday) | desktop, TUI, mobile | Which day the mini-calendar grid and its weekday header start on (issue #94). A pure display preference — never an Op, never converges between devices. The desktop Settings modal (Journal & Calendar) edits it, and the sidebar mini-calendar and date picker repaint at once. |
| `journal_title_format` | pattern | _unset_ (journal dates draw as today, `YYYY-MM-DD` in refs) | desktop, TUI, mobile | How a journal's date is **shown**, in the [pattern syntax below](#journal_title_format-patterns). Display only, like `week_start`: never an Op, the journal file stays `journals/YYYY-MM-DD.md`, no `title::` is written, and a ref is stored as `[[YYYY-MM-DD]]`. An invalid pattern is logged as a warning and ignored. The desktop Settings modal and the mobile Settings sheet edit it. A change there applies at once, and a pattern that does not validate is refused there. Typing a ref in this format is not rewritten to the stored form yet. |

##### `journal_title_format` patterns

The syntax is a subset of date-fns, the one Logseq uses for `:journal/page-title-format`, so a Logseq pattern works as is.
`YYYY-MM-DD` is accepted as an alias of `yyyy-MM-dd`.

| Token | Meaning | Example |
|---|---|---|
| `yyyy` / `YYYY` | year | `2026` |
| `MMMM` | month, long name | `December` |
| `MMM` | month, short name | `Dec` |
| `MM` / `M` | month, padded / unpadded | `03` / `3` |
| `dd` / `DD` | day, padded | `04` |
| `d` / `D` | day, unpadded | `4` |
| `do` / `Do` | day with ordinal | `1st`, `2nd`, `11th`, `22nd` |
| `EEEE` | weekday, long name | `Monday` |
| `EEE` / `E` | weekday, short name | `Mon` |

Any other character that is not an ASCII letter is copied as is.
Wrap letters you want kept in single quotes (`'Week of' d MMM`), and write `''` for one quote.
Month and weekday names are English.
A pattern is invalid, and ignored, when it is empty, has a letter run that is not a token (`yy`, `Q`, `ddd`), leaves a quote open, or lacks a year, a month or a day.

#### `[theme]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `preset` | string | `"outl-light"` | TUI, desktop, mobile | The light side of the pair, and the only preset used when `mode = "light"`. Unknown names fall through to `outl`. The desktop Settings modal writes this field via `Settings.theme`. |
| `preset_dark` | string, optional | `"outl"` for a fresh or wholly missing section; otherwise falls back to an explicit `preset` | TUI, desktop, mobile | The dark side of the pair, used when `mode = "dark"` or when `mode = "auto"` resolves dark. See the backwards-compatibility note below. |
| `mode` | `"light"` \| `"dark"` \| `"auto"` | `"auto"` | TUI, desktop, mobile | Which side of the pair to render. `"light"` and `"dark"` always resolve to their named side. `"auto"` follows the OS appearance setting — **except on the TUI**, which cannot read it and always resolves to the dark side (see [theming.md → Light / dark pair and `mode`](theming.md#light--dark-pair-and-mode)). |

**Backwards compatibility:** a config with only `preset` set behaves exactly as it did before `preset_dark` and `mode` existed.
`ThemeCfg` distinguishes that present legacy section from a wholly missing section: the former leaves `preset_dark` unset so `dark()` resolves to the explicit `preset`; the latter uses the new brand default pair, `outl-light` / `outl`.
Pinned by `a_config_with_only_preset_behaves_exactly_as_before` (`crates/outl-config/src/schema/ui.rs`).

**Both GUI clients now resolve the pair.**
Desktop and mobile both call the shared `get_theme_config` command (`outl-tauri-shared::commands::theme`), which resolves `[theme]` server-side (`preset_dark` already falls back to `preset`).
Both feed the result to the shared `installTheme` (`@outl/shared/theme`) to follow `mode` / `prefers-color-scheme` the same way the TUI's `resolve_preset_name` does.
See [theming.md → Light / dark pair and `mode`](theming.md#light--dark-pair-and-mode) for the client-by-client detail.

**The desktop now writes the whole pair.**
The flat `Settings` DTO (`crates/outl-desktop/src-tauri/src/settings.rs`) carries all three fields: `theme` (`preset`), `theme_dark` (`preset_dark`), `theme_mode` (`mode`).
`save` no longer restores any of them from disk, since the modal is now their sole owner.
A config that only ever set `preset` gets an explicit `preset_dark` (equal to `preset`) written on the first modal save.
That is a one-time, behaviour-preserving change to the file, since `ThemeCfg::dark()` already resolved to the same value implicitly.

`outl doctor` warns when a configured pair has two light or two dark sides (e.g. `mode = "light"` naming a dark preset) — a misconfigured pair, not a resolution bug.

Available presets: `outl`, `outl-light`, `ansi`, `ansi-light`, `logseq-light`, `dracula`, `solarized`, `nord`, `monokai`, `gruvbox`, `gruvbox-light`.
`outl theme list` prints them, including any of your own.
See [theming.md](theming.md) for the look of each.

Every preset also answers to `<name>-dark` / `<name>-light`, and the four pre-0.14 spellings still resolve: `default-dark` and `dark` → `ansi`, `light` → `ansi-light`, `default` → `outl`.
An existing `config.toml` needs no edit.

**Your own presets** go in `~/.config/outl/themes/<name>.toml` and are usable anywhere a preset name is — see [theming.md → Your own theme](theming.md#your-own-theme).
`outl doctor` warns about any file there that fails to load.

#### `[editor]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `vim_mode` | bool | `true` | desktop (settings only) | Stored and shown in the settings modal. The desktop key dispatcher does not read it, so `Normal`, `Insert` and `Visual` chords are live whatever it says. The TUI is vim-style by definition and ignores it. |
| `font_size` | integer (pixels) | `15` | desktop | Outline body font size. The TUI uses the user's terminal font; setting this has no effect there. |
| `diagrams` | `"pele"` \| `"off"` | `"pele"` | desktop, mobile | Mermaid fences. `"pele"` draws them with the built-in renderer. `"off"` leaves the highlighted source. The TUI ignores this and keeps the source. A plugin content transformer for `mermaid` still wins over both. Any other string fails to parse `config.toml`, the same way an unknown value does for the other enum keys. |

#### `[sync]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `transport` | `"iroh"` \| `"file"` | `"iroh"` | every client (TUI / desktop / mobile / MCP) | Which transport ships each device's `ops-<actor>.jsonl` to the others. `"iroh"` opens direct P2P QUIC connections to paired peers; `"file"` is the opt-out that relies on iCloud Drive / a shared filesystem. Missing `[sync]` defaults to iroh (P2P is the primary sync). |
| `relay_url` | string (URL) | _empty_ | every client (TUI / desktop / mobile / MCP), plus `outl peer pair` and `outl peer status` | iroh relay used for NAT traversal + fallback. Per device; each device reports the relay it is connected to when it syncs, and its peers store it as the way back. Empty means outl's default relay (`relay.outl.app`); set it to point at your own `iroh-relay`. Ignored when `transport = "file"`. See [relay.md](relay.md). |

#### `[snapshot]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `enabled` | bool | `true` | TUI / desktop / mobile | Master switch for materialised-state snapshots on disk. A **writing** CLI command honours it (`outl block append`, `outl batch`, …); a read (`outl page get`, `outl workspace info`) never writes one whatever this says. When `true`, `Workspace::apply` writes a snapshot every `op_threshold` ops so the next boot skips the full op-log replay. |
| `op_threshold` | integer (ops) | `10_000` | TUI / desktop / mobile | How many ops between snapshot writes. Lower = faster boot, more disk churn; higher = less churn, slower boot. |

#### `[storage]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `lru_cap` | integer (ops) | `20_000` | TUI / desktop / mobile | Maximum number of ops held in `JsonlStorage`'s in-memory cache. `0` keeps the legacy unbounded behaviour (every op resident forever). Any positive value caps the cache so RSS stays roughly constant regardless of workspace history; cold ops stay addressable through the per-actor offset index (`ops-<actor>.idx`). Mobile pins this to `min(lru_cap, 5_000)` to stay well under iOS jetsam. See [RFC #137](https://github.com/outlmd/outl/issues/137). |

#### `[tui]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `icons` | `"emoji"` \| `"nerd-font"` | `"emoji"` | TUI only | Selects the TUI chrome icon set. `emoji` works with ordinary terminal fonts; `nerd-font` opts into compact Font Awesome / Material Design Nerd Font glyphs. |
| `mouse_capture` | bool | `false` | TUI only | When `true`, the TUI captures mouse events: the scroll wheel moves the outline selection, a click selects the block under the pointer, and dragging selects a range that is copied as clean outl markdown to the OS clipboard on release. Default is `false` because capturing the mouse disables the terminal's own text-selection (Shift-drag). The keyboard yank (`yy` / `Y` / Visual `y`) always writes to the clipboard regardless of this flag. |
| `journal_stream` | bool | `true` | TUI only | When `true`, `j` on the last block of a journal day continues into the previous day that has something written, and `k` on the first block walks back toward today. Only plain `j` / `k` / arrows in Normal mode cross; `Ctrl+D`, `PgDn`, `G`, Insert, Visual and a zoomed block never do. Crossing never creates a journal file and never runs `auto-run` blocks. `false` restores the old stop at the day's edge. The TUI shows one day at a time, so the stream is by cursor, not by scrolling several days on screen. |

#### `[display]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `backlinks_order` | `"newest"` \| `"oldest"` | `"newest"` | every client (TUI, desktop, mobile) | Sort direction for the backlinks ("Linked from") list. `"newest"` puts the page holding the most recently created referencing block at the top; `"oldest"` flips it. Blocks within a page always keep document order. The TUI toggles it with `Ctrl+O` (see [shortcuts.md](shortcuts.md)); the desktop and mobile apps expose a direction button in the backlinks header. This is only the default for a workspace where no device has chosen yet. Once any device flips the order it is saved in the workspace and syncs, so this key is ignored for that workspace and there is no reset (issue #142, [RFC 0683](rfcs/0683-synced-backlinks-view.md)). |

#### `[assets]`

> **Why the bytes live in `assets/` and never in the op log:** [RFC 0202](rfcs/0202-file-assets.md).

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `max_bytes` | integer (bytes) | `104857600` (100 MiB) | every client that imports a file (CLI `outl asset add`, MCP `outl_asset_add`, desktop/mobile "Attach file") | Upper bound on a single uploaded file. A file over the cap is rejected before it is copied into `<workspace>/assets/`. `0` means unbounded. The `assets/` directory location itself is fixed, not configurable. |

#### `[reminders]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `enabled` | boolean | `true` | every client's delivery loop | Whether this device turns `remind::` rules into OS notifications. Defaults on because `remind::` on a block is already the explicit opt-in, and a device with no rules never fires (so it never prompts for permission either). Set `false` to keep the rules parsed and listed while never being interrupted by them. Read by the desktop and mobile poll loops and by the TUI's event-loop tick. |
| `quiet_hours` | string `"HH:MM-HH:MM"` | unset | desktop + mobile schedulers | A fire landing inside this window is **pushed to the window's end**, never dropped. Wraps midnight (`"22:00-07:00"`) and same-day windows (`"13:00-14:00"`) both work. An unparseable value is ignored rather than failing the config load — a typo here must never keep the app from opening. A fire pushed past its rule's own `until` is over, not deferred to the morning. |

Both are **device-local on purpose**: quiet hours are a property of *this* phone or laptop, not of the workspace.
The rule itself and a snooze converge through the op log; see [reminders.md](reminders.md).

#### `[telemetry]`

> **Why reporting is on by default, and the four conditions an event has to clear:** [RFC 0377](rfcs/0377-crash-reporting.md).

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `enabled` | boolean | `true` | `outl-telemetry`, at process start on every client | Whether this device sends a crash report when outl panics. Defaults on because a reporter nobody turns on answers nothing — the user this exists for is the one who hits a crash and never files an issue. What leaves the machine is an allowlist: client name, version, OS, architecture, panic location (`file:line`, fixed at compile time) and a scrubbed panic message. Never a workspace path, a page slug, block text, a hostname or a username. Set `false` to send nothing. A file this parser cannot read also sends nothing: the clients ask `outl_config::telemetry_enabled`, which refuses to read consent out of a fallback, because this is the one field whose default is the opposite of what a user may have asked for. |

This flag is the **third of four** conditions, and the other three are not yours to set.
The `sentry` cargo feature is off by default and a compile-time `OUTL_SENTRY_DSN` has to be present, so a binary you built yourself links no reporter at all whatever this says; no client reports when `CI` or `GITHUB_ACTIONS` is set.

It is **device-local**, like every preference here, but for a different reason than the rest.
The others are rendering or delivery choices about *this* screen or *this* phone.
This one is your consent, which belongs to you rather than to the hardware — so the fact that `~/.config` rides along with chezmoi, Migration Assistant and Time Machine works in your favour: turn reporting off on one machine and it is off on the next.

#### `[plugins]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `auto_update` | boolean | `false` | the desktop and mobile apps' update watcher | Whether this device applies a plugin [update](plugins.md#update) on its own. Off, the apps only show the update and wait for your click. On, an update that asks for no permission you have not approved is applied after the check (when the app starts or a workspace opens, then once a day), and the app says so (`Todoist updated to 0.2.1`). An update that asks for something new is never applied by this switch: it stays on the Update button. The terminal command `outl plugin update` does not read it. |

It is **device-local** because the plugin lockfile syncs between your devices and this choice is about one machine: turning it on here must not turn it on for a phone on a metered connection.

#### `[backup]`

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `enabled` | boolean | `true` | every client's background snapshot pass (TUI, desktop, mobile) | Take periodic local git snapshots of the workspace. Costs nothing on an unchanged workspace (no diff → no commit) and degrades to a logged warning where there is no `git` on `PATH`. |
| `interval_minutes` | integer | `30` | every client's background snapshot pass (TUI, desktop, mobile) | Minimum minutes between automatic snapshots. A **floor, not a schedule** — the pass wakes on this cadence and commits only when at least this long has passed since the newest snapshot, so a burst of edits never becomes a burst of commits. The elapsed time is read back out of the git history, so it survives a restart. |

Backups default **on** for the same reason reminders do.
The failures they catch — a bad projection, an `outl import` aimed at a workspace that already had pages, a page deleted with the app then closed — are ones you discover *after* the moment when you could have enabled a safety net.

Task-oriented guide with restore steps: [backups.md](backups.md).
Which clients run the automatic pass today, and the rules a client that wires it up must keep, live in [client-sync.md → Automatic backups](client-sync.md#automatic-backups).

They are **device-local**, and the repository lives **outside the workspace** — under `~/.config/outl/backups/<name>-<hash>.git`, with the workspace as git's `--work-tree`.
Two reasons:

- The workspace is a **sync surface** on every transport except iCloud.
  A `.git/` inside it means Syncthing / Dropbox / a shared mount replicate git's object store, index and lock files under eventual consistency.
- If you already keep your notes in your own git repo, outl must not touch it.
  It doesn't: your staging area, your branch, your hooks and your `info/exclude` are never read or written, and no snapshot is ever committed into your history.

`outl backup list|restore` find the repository automatically; a workspace you **move or rename** starts a fresh history (the old one stays on disk).

What is captured: `ops/` (the source of truth), `pages/`, `journals/`, `templates/`, `assets/`, and `.outl/config.toml`.
What is excluded: caches the next boot rebuilds — `.outl/snapshots/`, `*.idx`, lock files, `*.tmp`.

**A `.gitignore` in your workspace cannot exclude the captured paths.**
Work-tree ignore rules beat the backup repo's own exclusions, so a `*.jsonl` line used to drop the op log out of every snapshot while the CLI still printed commit ids.
Those paths are now staged with `git add --force`, and every snapshot **verifies that each `ops/*.jsonl` on disk is in the commit** before reporting success — a history missing the source of truth is reported as an error, not a backup.

> The iroh transport also reads `~/.outl/identity.key` (this device's ed25519 keypair, per-machine; under `$OUTL_DEVICE_DIR/iroh/` when that variable is set) and `<workspace>/.outl/peers.json` (the paired-device list, per-graph).
> Those are managed by `outl peer …`, not by this config file — see [sync.md → iroh transport](sync.md#transport-2-iroh-p2p).

---

## Environment variables

None of these is required.
They exist for tests, containers, managed machines and one-off runs.

| Variable | Effect | Details |
|---|---|---|
| `XDG_CONFIG_HOME` | Moves the config directory to `$XDG_CONFIG_HOME/outl/` (default `~/.config/outl/`), on every OS including macOS | [Layers](#configuration) |
| `OUTL_CONFIG_MANAGED` | `1`, `true`, `yes` or `on` makes every client refuse to rewrite `config.toml`, the same as `managed = true` | [Managed config](#managed-config) |
| `OUTL_DEVICE_DIR` | Redirects the [device store](device-store.md), the iroh identity (`<dir>/iroh/identity.key`) and backups to that directory. This process becomes a different device with its own node id | [sync-devices.md](sync-devices.md#troubleshooting) |
| `OUTL_TELEMETRY` | `0` sends no crash report from this one run. Any other value changes nothing | [privacy.md](privacy.md) |
| `CI`, `GITHUB_ACTIONS` | Any non-empty value stops crash reporting | [`[telemetry]`](#telemetry) |
| `RUST_LOG` | Log filter, for example `RUST_LOG=outl_sync_iroh=debug` | [development.md](development.md) |

## Recipes

| I want to | Put this in `~/.config/outl/config.toml` |
|---|---|
| Sync through iCloud Drive or Syncthing instead of P2P | `[sync]` `transport = "file"` |
| Use my own relay | `[sync]` `relay_url = "https://relay.example.com"` ([relay.md](relay.md)) |
| Send no crash reports | `outl telemetry off`, or `[telemetry]` `enabled = false` |
| Snapshot more or less often | `[backup]` `interval_minutes = 120`, or `enabled = false` ([backups.md](backups.md)) |
| Silence reminders at night | `[reminders]` `quiet_hours = "22:00-07:00"` |
| Fix a wrong journal date (container, Crostini) | `[calendar]` `timezone = "Europe/London"` |
| Weeks that start on Sunday everywhere | `[calendar]` `week_start = "sunday"` |
| Show journal dates as `Dec 14th, 2026` | `[calendar]` `journal_title_format = "MMM do, yyyy"` |
| Always dark, or always light | `[theme]` `mode = "dark"` or `"light"` |
| Mouse in the terminal UI | `[tui]` `mouse_capture = true` |
| Allow bigger attachments | `[assets]` `max_bytes = 524288000`, or `0` for no limit |
| Keep a Nix-managed config from being overwritten | `managed = true` |

`outl telemetry on` and `outl telemetry off` rewrite the whole file with every key that has a value written out, defaults included.
Keys you left unset (such as `[calendar] timezone`) stay unset.
Comments you added by hand are lost, and a file that does not parse is left alone with an error.
If you manage the file by hand, edit `[telemetry] enabled` yourself.

---

## Per-workspace config (`<workspace>/.outl/config.toml`)

Written by `outl init`; carries the device's per-workspace identity and (optionally) workspace-scoped overrides.

```toml
# Per-workspace config — auto-generated by `outl init`, can be
# hand-edited.

[workspace]
# LEGACY actor id (a ULID), seeded at `outl init`. This is NOT where a
# device reads the actor it writes under — that lives outside the
# workspace, in the device store (see below). Exactly one device adopts
# this value on first open; every other device mints its own.
actor_id = "01HKZX9YBPDC5XJZ3R8K2QGM7E"

# Machine id of the device that owns `actor_id`. Stamped when this
# file is CREATED, by the device that created it. Every other device
# reads it as "taken" and generates a fresh actor rather than sharing
# this one. Absent on a workspace created before the device store
# existed — and then nobody adopts `actor_id` at all.
actor_claimed_by = "01HKZXA1M4N7QF0V6T2WSD9YB3"

# Persistent storage backend. JSONL (one append-only `ops-<actor>.jsonl`
# per device) is the ONLY backend, so this is almost always omitted.
# Omitting it means "jsonl" — leave it out unless you have a reason.
storage = "jsonl"

[theme]
# Workspace-only override, read by the TUI only. When set, takes
# precedence over the global `[theme]` while the TUI has this workspace open.
preset = "monokai"
```

### Where the actor id actually lives

`.outl/config.toml` sits **inside** the workspace, so Syncthing, Dropbox, NFS, a shared volume and `git clone` all replicate it.
A device actor read from here would therefore be the *same* on two machines, both would append to one `ops-<actor>.jsonl`, and the loser's ops would disappear with no error.
(iCloud Drive never exposed this because it drops dot-prefixed paths, so `.outl/` never travelled.)

The actor a device writes under lives in the **device store** instead — a directory outside every workspace:

```text
$OUTL_DEVICE_DIR, else $XDG_CONFIG_HOME/outl, else ~/.config/outl/
├── machine-id                  # this device's id + its host binding
├── actor                       # device-wide actor (desktop + mobile)
└── actors/
    ├── <workspace-id>          # that workspace, at the directory it was bound to
    └── <workspace-id>.<hash>   # a second copy of it on this same device
```

Nothing to configure: it is created on first open.
Copying `.outl/config.toml` between machines is safe — the second machine sees `actor_claimed_by` naming someone else and mints its own actor.
Copying the whole workspace *directory* on one machine is safe too: the binding records which directory it belongs to, so a second live copy forks while a plain move or rename keeps its actor.

The store is not beyond reach of a *whole-`$HOME`* clone (Migration Assistant, a Time Machine restore, a VM image, chezmoi, NFS), so `machine-id` is bound to a hash of an OS identifier of the physical machine and reminted when that changes.
On iOS no such identifier is reachable, so a restored device backup is a known gap.
Details in [storage.md → Where the actor id lives](storage.md#where-the-actor-id-lives--outside-the-workspace).

### Other files in `.outl/`

| File | What it is | Synced |
|---|---|---|
| `config.toml` | This file | Only by a folder-sync tool that carries dotted paths (not iCloud) |
| `workspace-id` | The id every paired device shares. Pairing rewrites it on the joiner | Yes, by iroh |
| `peers.json` | Devices paired into this graph. Edit through `outl peer`, not by hand | Only by a folder-sync tool that carries dotted paths |
| `peers.toml` | An empty placeholder from older versions. Ignore it | No |
| `state/sync-pending.json`, `reminders-fired.json` | Per-device bookkeeping | No |
| `snapshots/` | Boot cache, rebuilt when missing | No |
| `repair-backup/`, `compact-backup/` | Copies written before `outl doctor --repair` and `outl compact --apply` change files | No |

`created_at` in `[workspace]` is the time `outl init` ran.
Nothing reads it for behavior.

### `[workspace] storage` and peer sync

| Field | Type | Default | Read by | Effect |
|---|---|---|---|---|
| `storage` | `"jsonl"` | `"jsonl"` (when absent) | TUI | Selects the persistent backend. JSONL is the only one, so the key is normally absent. The TUI treats **absent OR `"jsonl"`** as a shareable workspace and starts its peer-sync threads (the iroh transport + the filesystem poller); only an explicit non-`jsonl` value turns them off. |

This matters because a workspace **created by a GUI client or P2P sync** (not by `outl init`) seeds its `config.toml` without a `storage` line.
The TUI must read that absence as the jsonl default, or it would open such a workspace with **no peer sync at all**.
The symptom was the TUI never receiving a paired phone's edits — the desktop, which the phone had already reached over iroh, wrote those ops to the shared `ops/`, but the TUI never started a poller to notice.
Storage is a trait with one persistent impl (`JsonlStorage`); the `storage` key is a legacy selector from when a second backend was on the table, kept only so an explicit opt-out is still expressible.

---

## Precedence chains

### Workspace path

When you type `outl` (no args):

1. Subcommand-positional path (`outl page get … <PATH>`).
2. Global flag `--workspace <DIR>`.
3. `[workspace] last` from `~/.config/outl/config.toml`.
4. Current working directory (the `cd ~/notes && outl` fallback).

A path from `config.toml` that no longer exists on disk is skipped silently and the chain falls through to the next step.

### Theme

When the **TUI** decides which palette to render:

1. `--theme <preset>` CLI flag.
2. Per-workspace `[theme] preset` from `<workspace>/.outl/config.toml`.
3. The global `[theme]` pair from `~/.config/outl/config.toml`, resolved through `mode`.
4. Built-in default — `outl`.

The **desktop and mobile apps** have no flag and do not read the per-workspace file: they resolve the global `[theme]` pair only (`get_theme_config` calls `outl_config::load()`).
A `[theme] preset` in `<workspace>/.outl/config.toml` changes the TUI and nothing else.
The workspace override also reads `preset` alone, so `preset_dark` and `mode` there are ignored.

Unknown preset names fall through to the next step rather than erroring.

---

## Editing safely

The TOML reader (`outl-config::load`) is **forgiving by design**:

- Missing file → defaults, no warning (first launch is normal).
- Malformed TOML → defaults, the app boots normally, and the load carries the failure with it (`outl-config::load_result`).
- Unknown fields → ignored.
  Older binaries reading a newer config don't choke; you can add fields ahead of time.
- Partial schema (e.g. only `[theme]` populated) → other sections fall back to their per-section `Default`.

### A file that doesn't parse is never overwritten

Booting on defaults is recoverable: the file is still on disk, fix the comma, restart.
What used to make it unrecoverable was the write path.
Every client does *load → change one field → save*, and `save` writes the **whole** struct, so the first toggle in any UI replaced your theme, `vim_mode`, timezone and `[sync] transport` with defaults — one bad character and one click, and the original was gone ([issue #284](https://github.com/outlmd/outl/issues/284)).

So `outl-config::save` **refuses** when the file on disk does not parse:

- Changing a setting from the desktop Settings modal, the backlinks toggle, or the mobile reminders sheet fails with `settings not saved: <path> could not be read (line N: …). Fix that file, then try again`, shown in the app's error toast.
- The TUI prints the same line in its status line, and names it on the first frame after launch.
- `outl doctor` reports it as a warning ([Global preferences](doctor.md#what-it-checks)).
- Best-effort writes — persisting the workspace you just picked — are skipped and logged.

There is no force flag.
The escape hatch is the file itself: it is hand-editable by design, it is byte-for-byte intact, and the message names its path and the line that failed.

Saving (`outl-config::save`) publishes by rename: the new content lands in a hidden sibling scratch file (`.config.toml.tmp.<ulid>`), is `fsync`ed, renamed on top of `config.toml`, and the parent directory is `fsync`ed so the rename itself survives a power loss.
A crash mid-write never leaves a truncated config, and never leaves the scratch file behind — it is unlinked on every failure path, not just a failed rename.
Both `fsync`s matter here: a config that comes back zero-length silently resets the user to defaults (theme, vim mode, last workspace).

**The ULID in the scratch name is per write, and that is what makes concurrent saves safe.**
This file has several writers by design — the TUI and the desktop app share it, and people run both.
One shared scratch name meant one shared inode: the second writer's `create` truncated the body the first had already `fsync`ed, the first published those zero bytes, and the second then wrote through a descriptor pointing at the live `config.toml` while its own rename failed with "could not write … No such file or directory".

A zero-byte `config.toml` is the worst landing spot this file has, because **it is not treated as broken**.
Every field has a default, so an empty file parses into a complete config of defaults — the refusal above never fires, and the next save writes defaults over the lot.
Classifying zero bytes as unreadable is not the fix either: an empty `config.toml` is a legitimate config meaning "all defaults", and refusing to save over one would lock that user out of every settings toggle while telling them to repair a file that is not broken.
So the length stays uninterpreted and the cause is gone instead.

A scratch file a *killed* process leaves behind is swept on a later save, once it is more than 24 hours old.
The age is what keeps a live writer's scratch from being unlinked under it.

---

## Migrating from earlier versions

The desktop briefly stored its settings as JSON at `~/Library/Application Support/app.outl.desktop/settings.json` (and the actor at the same directory).
That path is no longer read.
If you upgrade from one of those builds:

- The desktop picks up `~/.config/outl/config.toml` (creates it on first save).
- The actor ULID at `~/.config/outl/actor` is generated fresh on first run; your local op log keeps writing under the new id.
- Your workspace's `ops/` directory is unchanged — only the **client's** identity rotates, not the workspace's history.

If you want to preserve the old actor id, copy it from the old path into `~/.config/outl/actor` before launching the desktop.

`journal_stream` crossing is Normal mode only: Insert (Backspace on an empty first block included), Visual, zoom and the mouse wheel never cross, and `k` ends on today even when it is empty.
