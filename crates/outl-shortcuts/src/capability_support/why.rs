//! Reasons repeated across rows, named once so a re-wording lands on
//! every row at once instead of some.
//!
//! Its own file because the parent sits against the 600-line guard
//! and these are the half of it that grows with every capability: a
//! verdict is three words, its reason is the sentence a user reads.
//! Keeping them here leaves the parent as the `match` — the part a
//! reader comes for.
//!
//! **The wording lives here, never in a client.** A client that
//! writes its own sentence is a second copy of the fact (root
//! `CLAUDE.md` invariant 12).

/// Snapshots fork the `git` binary (`outl_actions::backup`), and a
/// phone has no `git` on `PATH` — an App Store app cannot exec one
/// either. So mobile spawns the same pass every client does and that
/// pass answers `BackupError::GitMissing` on every tick, which is a
/// `warn!` the user never reads.
///
/// `Missing`, not `NotApplicable`: `[backup] enabled` defaults to on,
/// so this user genuinely wants their notes snapshotted rather than
/// being someone the input device makes the question meaningless for
/// (the distinction `NO_TELEMETRY_TOGGLE_IN_THE_TUI` draws). The reach
/// is a computer on the same workspace, and the nudge names it.
pub const NO_GIT_ON_THE_PHONE: &str =
    "Automatic backups need `git`, which phones don't have — a computer syncing this workspace \
     snapshots it for you. Your notes are still safe here: deleting is never permanent, and \
     every edit syncs to your other devices.";

/// Every client renders a table (`outl_md::table` is shared), and
/// only the terminal has nowhere to put one that does not fit: the
/// outline wraps a long line rather than scrolling it sideways, so
/// the rows are all still there and the columns stop lining up.
/// The GUI clients scroll the grid inside the block.
pub const TUI_TABLE_NO_SCROLL: &str =
    "A table wider than the pane wraps instead of scrolling sideways — every row is still \
     there, the columns just stop lining up. Widen the terminal, or open the page in the \
     desktop app.";

/// The TUI has no marketplace UI at all — installing an
/// unlisted or registry plugin from inside the terminal client
/// goes through the CLI, not a browse-and-tap surface.
pub const NO_TUI_MARKETPLACE: &str =
    "Browsing and installing plugins from a marketplace isn't in the TUI — install by id \
     from a terminal with `outl plugin install <id>`, or use the desktop or mobile app.";

/// The TUI *does* draw a month grid (`view/sidebar.rs`
/// `render_calendar`, `Ctrl+E` to open the sidebar) with a dot on
/// every day that has a journal and a bullseye on today — but the
/// grid is a read-out, not a control: `SidebarSection::Calendar`
/// reports `0` items, so the cursor never enters it, and
/// `sidebar_activate` returns without doing anything on that
/// section. The month shown follows wherever the user already is.
///
/// So the *grid* half of this capability is present and the
/// *random-access jump* half is not, which is what `Partial`
/// means. The previous verdict here was `Missing` with the
/// wording "There's no calendar grid here", on both the TUI and
/// the desktop — neither was true.
pub const TUI_CALENDAR_IS_READ_ONLY: &str =
    "The TUI's month grid shows which days have journals but can't open one — press \
     `g [` / `g ]` to step a day, or open the quick switcher (Ctrl+P) and type the date \
     (YYYY-MM-DD) to jump straight there.";

/// The TUI paints the nested-pages list below the backlinks
/// (`view/namespace.rs`) but `j` / `k` stop at the backlinks
/// section — `Focus` has exactly two variants (`Outline`,
/// `Backlink`) and adding a third touches 36 call sites across
/// 12 files, each one a decision about what `d`, `x` and `i`
/// mean over a page row. So the *list* half of this capability
/// is present and the *open it from the list* half is not,
/// which is what `Partial` means (same shape as
/// `TUI_CALENDAR_IS_READ_ONLY`).
///
/// Folding is part of the section on desktop and mobile; the terminal
/// has no fold for it either.
pub const TUI_NESTED_PAGES_ARE_READ_ONLY: &str =
    "The TUI lists nested pages but can't open one from that list — press Ctrl+P and type \
     the page name (`os/linux`) to jump there. The list can't be folded in the terminal either; it always shows.";

/// The terminal draws every backlink row and has no clause model, so a
/// filter saved for the page (it syncs, RFC 0683) is simply not applied.
pub const TUI_NO_BACKLINK_FILTER: &str =
    "The terminal lists every backlink to the page, even when the desktop app saved a filter for it. The desktop app can narrow them, and the phone shows that filter.";

/// The phone applies the synced filter and shows its chips with "N of M",
/// and a chip's × removes that clause. It has no popover to add one.
pub const MOBILE_PARTIAL_BACKLINK_FILTER: &str =
    "The phone shows the filter saved for this page and lets you remove a part of it with ×. Adding one is in the desktop app.";

/// The TUI has no pairing flow (no ticket display, no scanner) —
/// pairing a device against a TUI-run workspace goes through the
/// CLI's `outl peer pair` / `outl peer qr`, run from a separate
/// terminal.
pub const NO_TUI_PAIRING: &str = "Pairing a new device isn't in the TUI — run `outl peer \
     pair` or `outl peer qr` from a terminal, or pair from the desktop or mobile app.";

/// `SyncPanel.tsx` only ever calls `peerPairHost()` — its own doc
/// comment says "There is no camera path here." A desktop user
/// can invite a device in, but has no way to *join* an existing
/// workspace from the desktop UI itself.
/// Neither the TUI nor the desktop can put buttons on the banner
/// it already shows, and the reason is the same in both: the
/// delivery channel carries no callback. The TUI writes an OSC 9
/// escape, which is one string to the terminal. The desktop goes
/// through `tauri-plugin-notification`, whose `ActionType` /
/// `register_action_types` / `onAction` surface is `#[cfg(mobile)]`
/// — its desktop `show()` spawns `notify-rust` and drops the
/// handle, so there is nothing to attach an action to and nothing
/// to hear back from.
///
/// Both clients already have a surface that does the same job in
/// one more keystroke, so the nudge names it rather than
/// apologising.
pub const NO_BANNER_ACTIONS: &str =
    "Reminder banners can't carry buttons here — open the reminders list (g n in the \
     TUI, Cmd/Ctrl+Shift+R on desktop) to snooze or tick off what came due.";

/// `outl capture` is a terminal command, so the TUI user already
/// has every route a desktop has — and the TUI drains the inbox
/// once, at boot, because nothing in it watches the folder. So a
/// capture made while the TUI is up waits for the next launch,
/// where a GUI client lands it within a second of coming back.
pub const TUI_CAPTURE_LANDS_AT_LAUNCH: &str =
    "A line captured with `outl capture` lands the next time you start outl here — the \
     desktop and phone apps pick one up while they're running.";

/// The desktop drains the inbox, so every capture lands; what it
/// does not have is a gesture of its own. There is no outl menu bar
/// item, Service or global hotkey that writes a capture, so the
/// entry point is `outl capture` and whatever the user wires it
/// into. Named as the gap it is rather than claimed as parity with
/// a widget and a share sheet.
pub const DESKTOP_CAPTURE_HAS_NO_SYSTEM_GESTURE: &str =
    "Capturing from outside the app runs `outl capture \"your line\"` — wire it to a \
     Shortcut, a macOS Service or a hotkey and it lands here on the next window focus.";

/// Neither the TUI nor the desktop renders a keyboard accessory
/// bar: both are driven by a physical keyboard, where every
/// toolbar action is a fixed chord from `defaults.rs`. A chord
/// does not move, so there is no order to pin and nothing a
/// lock would buy — this is a property of the input device, not
/// work left undone.
/// Capture on the keyboard clients is two steps: jump to today,
/// then add the block. Every piece exists; the one-gesture shape
/// from mobile's bottom bar does not.
pub const TUI_CAPTURE_IS_TWO_STEPS: &str =
    "There's no one-key capture here. Press `t` to jump to today's journal, then add the \
     block there. The quick switcher (`Ctrl+P`) takes you back.";
pub const DESKTOP_CAPTURE_IS_TWO_STEPS: &str =
    "There's no one-click capture here. Press Cmd+J to open today's journal, then add the \
     block at the end. The quick switcher (Cmd+P) takes you back.";

/// Only the TUI lacks a task list now. The query block answers the
/// same question inside any page, so the nudge points there.
pub const NO_TASK_LIST: &str =
    "There's no task list here yet. Add a `query` code block with `status: open` to any page \
     and it lists every open task in the workspace.";

/// Only mobile's Tasks sheet expands subtasks inline. The desktop panel
/// is one row per task, and the subtasks sit under it on the page.
pub const NO_INLINE_SUBTASKS: &str =
    "The task list doesn't expand subtasks here. Open the task to see its subtasks in the page.";

/// The TUI has no task list to expand anything in (`NO_TASK_LIST`), so
/// its sentence points at the page outline, where a task's subtasks are
/// already its children.
pub const TUI_SUBTASKS_LIVE_IN_THE_PAGE: &str =
    "There's no task list here to expand. A task's subtasks are its children in the page, \
     so open the page and unfold the task.";

/// The TUI paints the fence bytes. Diagrams are a GUI surface.
pub const TUI_KEEPS_MERMAID_SOURCE: &str =
    "The terminal keeps a mermaid fence as source. Open the page in the desktop or mobile \
     app to see the diagram.";

pub const NO_SOFT_KEYBOARD_BAR: &str =
    "There's no on-screen toolbar to pin here — these actions have fixed keyboard \
     shortcuts, so they never move.";

pub const NO_SOFT_KEYBOARD_BAR_TO_CUSTOMIZE: &str =
    "There's no on-screen toolbar to customize here. These actions are reached from the keyboard.";

/// The TUI is a process a user starts from a shell; no desktop
/// environment hands it a double-clicked file, and there is no
/// bundle for a file manager to offer. The equivalent is the
/// shell, which the user is already in.
pub const NO_TUI_FILE_HANDOFF: &str =
    "A file manager has no terminal client to hand a file to — open the file in the \
     desktop app, or paste its text into a block.";

/// The command is registered on mobile and nothing delivers a
/// path to it: neither `tauri.conf.json` declares a share-sheet
/// / document-type association, so iOS and Android never offer
/// outl in "Open in". The import itself would work the moment
/// one does.
pub const NO_MOBILE_SHARE_TARGET: &str =
    "Opening a file into outl from another app isn't wired up on mobile yet — send it to a \
     computer and open it there, or paste the text into a block.";

/// The TUI has no settings screen of any kind, so there is no
/// surface for a toggle to live on — and the command that does the
/// same job runs in the terminal the TUI was started from, which
/// the user already has open.
///
/// `Missing`, not `NotApplicable`: reporting is on by default, so
/// the opt-out is something this user genuinely needs rather than
/// something the input device makes meaningless. The reach is one
/// command away, and the nudge names it.
pub const NO_TELEMETRY_TOGGLE_IN_THE_TUI: &str =
    "Crash reporting is switched from the terminal here — run `outl telemetry off` to stop \
     sending reports, or `outl telemetry status` to see where it stands.";

/// The TUI and the CLI both report and neither says so unprompted.
///
/// Not a gap in the *information*: `docs/privacy.md` carries the
/// full field list and `outl telemetry status` answers honestly.
/// It is a gap in **when** the user meets it, which is the half
/// RFC 0377 section 6 says the legitimate-interest footing needs.
///
/// Left open rather than closed quietly, because the obvious fix
/// is not obviously right: a terminal's first-run output is a
/// contract with whatever is reading the pipe, and printing into
/// somebody's script is its own defect. That is a product call,
/// recorded in RFC 0377's declared gaps.
pub const NO_PROACTIVE_NOTICE_IN_THE_TERMINAL: &str =
    "Crash reporting is on, and the terminal does not announce it the way the apps do — run \
     `outl telemetry status` to see where it stands, or read the full list of what a report \
     carries at outl.app/privacy.";

/// The TUI's sentence, and written client-agnostic all the same: `"> "`
/// at the front of the block is a quote everywhere, and it is the same
/// text `toggle_quote` writes.
///
/// So it names no client and no command of its own. A client-specific
/// sentence here would be a second copy of one fact, and the fact is a
/// markdown convention rather than a surface — `docs/client-editing.md`
/// is its owner, not this catalog.
///
/// It does not mention the apps' `/quote`. The nudge is read by
/// someone already holding a block they want quoted, and a sentence
/// that sends them to another device to type two characters they can
/// type here is worse than the gap: the same reason
/// the retired mobile trash nudge dropped its `outl trash list` clause.
pub const TYPE_THE_QUOTE_MARKER: &str =
    "There's no one-gesture blockquote here yet. Type `> ` at the front of a block to quote \
     it, and delete those two characters to unquote it. On a task block it goes after the \
     marker rather than before it, which is what keeps the checkbox.";

pub const DESKTOP_HOSTS_ONLY: &str =
    "The desktop can host a pairing (show the QR / ticket) but has no camera to scan one — \
     to join an existing workspace from a desktop, run `outl peer pair` in a terminal.";

/// The phone's `/` menu is a branch of the chip strip above the
/// keyboard, and only a page's own blocks mount that strip. A block
/// edited from its "Linked from" row has an editor of its own and no
/// strip, so `/` types a slash there while the desktop and the TUI
/// open the menu on the same row.
pub const MOBILE_SLASH_MENU_NOT_IN_LINKED_ROWS: &str =
    "The `/` menu opens in a page's own blocks. In a block you edit from \"Linked from\", it \
     isn't there yet — open the block's page to use `/` on it.";

/// Same gap as [`MOBILE_SLASH_MENU_NOT_IN_LINKED_ROWS`], one row
/// down: `/date` is a row of that menu, so a row without the menu has
/// no picker either. The link it would insert can still be typed.
pub const MOBILE_DATE_PICKER_NOT_IN_LINKED_ROWS: &str =
    "`/date` opens the calendar in a page's own blocks. In a block you edit from \"Linked \
     from\", open the block's page first, or type the day as `[[YYYY-MM-DD]]`.";

/// The TUI ships the drag (`outl-tui/src/actions/mouse.rs` turns a
/// left drag into `Mode::Visual` and copies the range on release), but
/// only with `[tui] mouse_capture` on, which is off by default because
/// capturing the mouse takes the terminal's own text selection away.
pub const TUI_DRAG_NEEDS_MOUSE_CAPTURE: &str =
    "Dragging across blocks selects them once `[tui] mouse_capture = true` is set in \
     `outl.toml`. It is off by default because it replaces the terminal's own text selection. \
     Without it, press `V` to start a range and `j` / `k` to grow it.";

/// Mobile grows a range by tapping (`lib/block-selection.ts`), not by
/// dragging, because a drag on a phone is the page scrolling.
pub const MOBILE_SELECTS_BY_LONG_PRESS: &str =
    "On the phone a drag scrolls the page. Long-press a block, choose \"Select blocks\", then \
     tap another block to grow the range.";

/// The terminal draws whatever font and size it was given; outl only
/// sends characters.
pub const THE_TERMINAL_OWNS_THE_FONT: &str =
    "The terminal sets the text size. Change the font size in your terminal's settings.";

/// `editor.font_size` reaches the desktop's Settings and its config,
/// and nothing reads it when the outline is drawn (issue #631).
pub const DESKTOP_FONT_SIZE_NOT_APPLIED: &str =
    "Settings → Font size is saved but the desktop doesn't apply it yet (issue #631). The text \
     stays at its default size until that lands.";

/// The TUI has no menu on an inline token, so the copy it can offer is
/// the block's, or the terminal's own selection.
pub const TUI_COPIES_THE_WHOLE_BLOCK: &str =
    "There's no copy for one link, ref or tag here. `yy` copies the whole block as markdown, \
     and the terminal's own selection copies any part of it.";

/// Mobile's long-press sheet acts on the block, not on the token under
/// the finger, so copying one link goes through the editor.
pub const MOBILE_COPY_A_LINK_BY_EDITING: &str =
    "Long-press acts on the whole block, so there's no copy for one link, ref or tag yet. \
     Tap the block to edit it, then select the text and copy it.";

/// A terminal draws characters, so an image in a block is a 🖼
/// placeholder (`outl-tui/src/view/inline.rs`).
pub const NO_IMAGES_IN_THE_TERMINAL: &str =
    "The terminal can't draw images, so a block shows a placeholder for one. Open the page \
     in the desktop or mobile app to see it.";

/// `imageOpenAttrs` returns no handler on the desktop, so a click on an
/// image does nothing.
pub const DESKTOP_IMAGES_HAVE_NO_VIEWER: &str =
    "Clicking an image doesn't open a viewer on the desktop yet. Open the file from the \
     workspace's `assets/` folder in another app to see it larger.";

/// The TUI has no multi-day viewport: its cursor crosses the day boundary
/// instead, which is the reach half of the stream and not the view half.
pub const TUI_JOURNAL_IS_ONE_DAY_AT_A_TIME: &str =
    "The TUI shows one day at a time; moving past the last block continues into the previous \
     day that has something written.";

/// The terminal client opens the workspace before it draws a frame
/// that could hold a button: on failure it puts the terminal back and
/// exits with the error. The reason is shown, the retry is a new run.
pub const TUI_OPEN_FAILURE_EXITS: &str =
    "If the workspace can't be opened, outl prints why and exits. Fix the cause and run it \
     again, or pass a different folder as the argument.";

/// Mobile shows why the open failed, but its workspace root is fixed
/// and nothing re-runs the opener inside a session, so a fresh launch
/// is the retry.
pub const MOBILE_OPEN_FAILURE_NEEDS_RELAUNCH: &str =
    "If the workspace can't be opened, outl shows why. Quit and reopen outl to try again. \
     There is no retry button here yet.";

/// The terminal paints text, so a plugin view that only has a rich
/// (HTML) form shows as a one-line note and the outline stays.
pub const TUI_TEXT_VIEWS_ONLY: &str =
    "The terminal shows a plugin's text views only. A rich view shows a note instead; open \
     the page in the desktop or mobile app to see it.";

/// A terminal draws the block as characters, so no assistant can find a
/// text field to read or correct.
pub const TUI_NO_TEXT_FIELD_FOR_ASSISTANTS: &str =
    "A terminal shows the block as characters, not as a text field, so writing assistants \
     cannot read or correct it. Edit the block in the desktop app.";

/// On a phone the keyboard owns correction, not the app.
pub const MOBILE_KEYBOARD_DOES_THE_CORRECTING: &str =
    "Corrections come from the phone's keyboard: its own spell check, or a keyboard app \
     such as Grammarly's.";
