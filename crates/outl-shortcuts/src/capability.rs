//! Every user-facing capability that has no [`crate::Action`] and is
//! therefore invisible to [`crate::support::support`]'s exhaustive
//! `match`.
//!
//! [`crate::Action`] names a thing a chord can fire; `lookup()`
//! resolves a chord to one. Page history, the plugin marketplace, a
//! calendar grid, and pairing a new device are not reached by a
//! chord on any client — they're a button, a sheet, a slash command.
//! That does not make them un-trackable: it makes them a second
//! catalog, sharing the [`crate::support::Support`] vocabulary but
//! not the chord one. See RFC 0253.
//!
//! Variants are grouped alphabetically; there's no help-overlay
//! ordering to preserve here the way there is for [`crate::Action`].

use serde::{Deserialize, Serialize};

/// A user-facing capability that is NOT reachable through a chord.
///
/// **Do not add a capability that already has an [`crate::Action`].**
/// Folding the backlinks (`ToggleBacklinks`), block properties
/// (`OpenProperties` / `AddProperty`) and reminders (`OpenReminders` /
/// `InsertRemind`) already have chords, tracked in the `Action` table,
/// each with its own per-client verdict. A second entry here for the
/// same fact would be two catalogs disagreeing about it, which is the
/// drift RFC 0253 exists to prevent.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Capability {
    /// Viewing the op log's history for the open page (desktop:
    /// `TimelinePanel`, the page header's `⏱` button). Read-only —
    /// it shows the past, it does not restore it.
    PageHistory,
    /// Renaming a page from the app: a text prompt, every `[[old]]` and
    /// `#old` mention respelled in the same batch, and a confirm to
    /// merge when the new name already belongs to another page.
    ///
    /// The route is `outl_actions::rename_page`, shared by every
    /// surface. A journal cannot be renamed on any client: its slug is
    /// its date.
    PageRename,
    /// Merging one page into another: pick or type the target,
    /// confirm, and the source's blocks move under it with its links
    /// rewritten and a summary of what moved and what conflicted
    /// (RFC 0557).
    ///
    /// Distinct from [`Capability::PageRename`], which only reaches a
    /// merge when the new name is taken. This one starts from the
    /// merge. The route is `outl_actions::merge_pages`. A journal
    /// cannot be the source.
    PageMerge,
    /// Browsing the official plugin registry and installing from it
    /// (as opposed to configuring an already-installed plugin, which
    /// every client can do).
    PluginMarketplace,
    /// A month-grid, random-access "jump to this date" widget for
    /// journal navigation, distinct from the `PrevDay` / `NextDay` /
    /// `OpenToday` step chords every client already has.
    Calendar,
    /// Instantiating a structural or callable template under a
    /// block, and browsing which templates exist.
    Templates,
    /// Attaching a file (paste, drag-drop, or an explicit upload
    /// picker) so it lives under `assets/` and gets a markdown link.
    Assets,
    /// Pairing a new device into the workspace's peer set — hosting
    /// a ticket / QR for another device to scan, or scanning one.
    PeerPairing,
    /// Acting on a reminder from the notification itself — snoozing
    /// or marking it done from the banner's own buttons, and being
    /// taken to the block when the banner is tapped.
    ///
    /// Distinct from *delivering* the notification, which every
    /// client does. This is whether the banner is a dead end: a
    /// client without it can still buzz you, but you have to open
    /// the app and find the block by hand.
    ReminderNotificationActions,
    /// Browsing the pages nested under the open page's namespace —
    /// `os` listing `os/linux` and `os/linux/debian` — and opening
    /// one from that list (issue #275).
    ///
    /// Distinct from the backlinks section, which every client has in
    /// full: backlinks are blocks that *point here*, this is pages
    /// that *live under here*. The two are derived from different
    /// sources (referencing blocks vs. page titles) and a client can
    /// ship one without the other.
    NestedPages,
    /// Pinning the on-screen keyboard toolbar's button order so it
    /// stops rearranging itself by usage, plus resetting that usage
    /// back to the shipped layout.
    ///
    /// Presupposes a toolbar whose order *moves on its own*, which
    /// is a soft-keyboard affordance: a client driven by a physical
    /// keyboard reaches the same actions through fixed chords, so
    /// there is no order to pin.
    ToolbarOrderLock,
    /// Choosing what the on-screen keyboard toolbar holds: per context
    /// (text, code, table), showing, hiding, reordering and adding
    /// command or plugin buttons.
    ///
    /// Distinct from [`Capability::ToolbarOrderLock`], which only
    /// decides whether usage may move the buttons already there.
    ToolbarCustomization,
    /// Being handed a file by the operating system — "Open With →
    /// outl" in a file manager, or a share sheet — and having it
    /// arrive as a page under the `open-in/` namespace.
    ///
    /// This is about the **OS integration**, not the import: the
    /// `open_external_file` command is registered on every Tauri
    /// client, so any of them can import a path it is given. What
    /// differs is whether the platform ever hands one over.
    OpenExternalFile,
    /// Rendering a markdown table a user wrote as a table, rather
    /// than as the pipe rows it is on disk.
    ///
    /// Every client **models** one — `outl_md::table` is shared, so
    /// the cells and the alignment are read identically everywhere
    /// (issue #329). What differs is what the client can do with a
    /// table too wide for the space it has.
    ///
    /// Not about *editing* a table: no client has add-row /
    /// add-column, by design, and the block's raw markdown is what
    /// gets edited on all three. A capability every client lacks
    /// equally would be a row that says nothing.
    TableRendering,
    /// Taking a local, versioned snapshot of the workspace on a timer,
    /// without the user asking.
    ///
    /// `[backup] enabled` defaults to **on**, so a client without this
    /// is a client whose user believes they have a safety net and does
    /// not. That is the whole reason it is a row: the setting says yes
    /// everywhere, and only some clients can keep the promise.
    ///
    /// Not about *restoring* one — `outl backup restore` is a terminal
    /// command on every platform that has a terminal, and no GUI client
    /// has a restore surface. This row is only whether snapshots happen
    /// on this device while the app runs.
    AutomaticBackups,
    /// Reading the trash back: listing what has been deleted and
    /// putting a block back where it was deleted from (issue #287).
    ///
    /// Invariant 6 makes delete a `Move(node, TRASH_ROOT)`, so every
    /// client already *preserves* deletions. This is the other half —
    /// whether a client can show them and undo one. Distinct from
    /// `Undo`, which has a chord and only reaches the current
    /// session's stack: this reaches a deletion from any device, on
    /// any day, because it reads the op log rather than a stack.
    Trash,
    /// Adding a block to the end of today's journal from wherever the
    /// user is, in one gesture, without navigating there first.
    ///
    /// Distinct from `OpenToday`, which every client has: that moves
    /// you, this keeps you where you are and only writes. Mobile's
    /// bottom bar `+` is the reference shape.
    QuickCapture,
    /// Adding a line to the journal from **outside** the app — without
    /// it being on screen, and without opening it first.
    ///
    /// Distinct from `QuickCapture`, which is the same destination from
    /// inside the app: that one keeps you where you are, this one does
    /// not need you to be there at all. The gestures are a Home or Lock
    /// Screen widget, a share sheet, Siri or the Action button, a quick
    /// settings tile, a macOS Service or a hotkey daemon.
    ///
    /// Every route goes through the capture inbox rather than the op log
    /// (RFC 0363): the writer is a different process that cannot hold
    /// the workspace open, so it leaves one file and the app lands it.
    /// That is also what this row is really about — a client without a
    /// drain cannot have the capability, however many gestures the OS
    /// offers.
    CaptureOutsideTheApp,
    /// One list of the workspace's open tasks (`TODO` / `DOING`), each
    /// row opening its block — the first 200, with the uncapped count
    /// shown beside them.
    ///
    /// A ` ```query ` block with `status: open` answers the same
    /// question on every client, inside a page; this is whether the
    /// client has a place for it of its own.
    TaskList,
    /// Expanding a task's subtasks inline in the task list, with the
    /// progress shown on the parent.
    ///
    /// Mobile does it with a pinch (or the disclosure button) on a row
    /// of the Tasks sheet. Everywhere else the subtasks live under the
    /// task on its own page.
    TaskSubtasks,
    /// Drawing a mermaid fence as a diagram.
    ///
    /// Desktop and mobile do this with Pele when `[editor] diagrams`
    /// is `pele` (the default). `off` leaves the highlighted source
    /// on those two. The TUI has no diagram surface and keeps the
    /// fence as source either way.
    DiagramRendering,
    /// Typing `/` inside a block to get a filterable list of commands,
    /// and running one from there without leaving the keyboard.
    ///
    /// Distinct from whether the client can *run* the things that list
    /// offers. [`Capability::Templates`] and [`Capability::Assets`] ask
    /// that, and both are `Full` everywhere; a client can have every
    /// command behind a sheet and still have no `/`. This row is only
    /// whether the editor itself answers the key.
    ///
    /// It is also not the command palette. That has an
    /// [`crate::Action`] (`OpenCommandPalette`) and is tracked there —
    /// a second entry for one fact is the drift RFC 0253 prevents.
    SlashCommandMenu,
    /// Picking a day on a month grid from the `/date` row of the `/`
    /// menu, and getting `[[YYYY-MM-DD]]` at the caret with the caret
    /// after it — the catalog's `date` insert command, fed the slug the
    /// user picked rather than one they typed.
    ///
    /// Not navigation: that is [`Capability::Calendar`], which opens a
    /// day, while this writes a link to one and leaves the user in the
    /// block. And not the menu: that is [`Capability::SlashCommandMenu`],
    /// which is whether `/` answers at all; this is whether the one row
    /// that needs an argument can collect it without a typed offset.
    SlashDatePicker,
    /// Turning crash reporting off.
    ///
    /// Reports are **on by default** (RFC 0377), so a client without
    /// this is a client whose user has no opt-out — and the
    /// legitimate-interest footing the whole feature stands on is the
    /// user's ability to say no. That makes a missing toggle a legal
    /// problem, not a thinner settings screen.
    ///
    /// Not about *what* gets sent: the allowlist lives in
    /// `outl_telemetry` and is identical on every client, as is the
    /// promise that no note text is part of it. This row is only
    /// whether the person on the device can switch it off from where
    /// they are.
    CrashReportingOptOut,
    /// Telling the user, unprompted, that crashes are sent.
    ///
    /// The sibling of [`Capability::CrashReportingOptOut`] and not the
    /// same question. That row asks whether the user *can* say no;
    /// this one asks whether they were ever told there was something
    /// to say no to.
    ///
    /// Both halves are load-bearing for the same reason, and RFC 0377
    /// section 6 is explicit about it: reporting is on by default, so
    /// the legitimate-interest footing rests on **disclosure coming
    /// first**. A user whose first notice is reading the source has
    /// not been disclosed to, and a client that reports without ever
    /// saying so has the opt-out and still not the consent story.
    ///
    /// "Proactive" is the whole content of the verdict. `outl
    /// telemetry status` answers truthfully and answers only when
    /// asked, which is a different thing from arriving unasked, so a
    /// client that has the command and no notice is `Missing` here
    /// rather than `Full`. `docs/privacy.md` is disclosure too, and it
    /// is not in the product.
    CrashReportingDisclosure,
    /// Knowing which build is running, and reaching the project
    /// from inside the app: the source, the issue tracker, the
    /// sponsor page.
    ///
    /// Two halves of one question, because a user who hits a bug
    /// needs both at once — a report without a version number is a
    /// report nobody can act on, and a version number with no
    /// tracker is a fact with nowhere to go.
    ///
    /// Not the same as *shipping* an update: no client self-updates,
    /// and a row every client lacks equally would say nothing. This
    /// is only whether the app tells you where you stand.
    AboutAndSupport,
    /// Expanding `![[page]]` where it is written: the target page's
    /// outline is rendered read-only under the block carrying the
    /// token, four levels deep.
    ///
    /// Distinct from the block embed `!((blk-…))`, which expands one
    /// block and the subtree below it. A page embed starts at the page
    /// root, so what it pulls in is that page's top-level blocks — and
    /// it names its target the way the user wrote it, so renaming the
    /// page respells the token exactly as it respells a `[[page]]`
    /// ref.
    ///
    /// Distinct from that plain `[[page]]` ref too, which links
    /// without expanding. Both are page references and both produce
    /// the same backlink, which is why this row has to exist: a client
    /// that renders the link and not the expansion looks identical
    /// from the target page's side, and the difference only shows on
    /// the page doing the embedding.
    ///
    /// Not about editing through it — the expansion is read-only
    /// everywhere, by design — and not about embedding part of a page,
    /// which is what a block embed is for.
    PageEmbed,

    /// Editing a block in place from a backlink row, without leaving
    /// the page being read.
    ///
    /// Covers the **direct** backlink rows **and the children drawn
    /// under each** (a citing block's subtree, up to four levels, all
    /// three clients edit and navigate it), and a verdict here is a
    /// claim about **nine** operations plus a way to the source page,
    /// rather than about one surface. The nine: the text edit, task
    /// state, delete, indent, outdent, move up / down, and creating a
    /// block below / above (below a citing block is its first child, above
    /// is the sibling before it; `outl_actions::backlinks_create` owns that
    /// rule). Each acts on the referencing block on its
    /// *own* page, and all three clients perform every one of them,
    /// which is why `outl-mobile`'s `capability_parity.rs` names every
    /// command behind this row — creation was the one that went
    /// unrecorded while mobile shipped a subset and nothing in any
    /// build could notice.
    ///
    /// A one-tap **mark DONE** is deliberately not one of the nine.
    /// `Action::MarkDone` owns that verdict and declares it `Missing`
    /// on mobile, whose long-press sheet draws eight rows and no
    /// mark-done; a capability row claiming it as well would be two
    /// catalogs disagreeing about one operation, which is the shape
    /// `outl-shortcuts/CLAUDE.md` forbids.
    ///
    /// The namespace-mention rows (`namespace_backlinks`) stay
    /// read-only: that list is capped, so it is a different surface
    /// with a different question.
    ///
    /// A capability and not an `Action` on purpose. Many chords reach
    /// it and none of them is *the* chord for it, and
    /// `Action::ToggleBacklinks` already covers folding the section,
    /// which is a different fact. Recording this one there would be two
    /// catalogs disagreeing about one thing.
    ///
    /// Indent / outdent / move on a **citing block** still have no
    /// visible result (its siblings are not drawn and the effect lands on
    /// a page the user is not looking at). On a **child** they do: the
    /// subtree is on screen and the next refetch shows the new shape.
    /// That cost on the root is accepted on every client and written down
    /// in `docs/superpowers/specs/2026-11-19-backlink-inline-edit-design.md`
    /// rather than declared `Partial`.
    ///
    /// Every client is `Full`. The way to the source page is its own row,
    /// [`Capability::BacklinkOpenContext`]: the TUI was `Partial` here
    /// until `g o` gave its panel a gesture that opens it.
    BacklinkInlineEdit,

    /// Opening the page a backlink row's block lives on, **at** that
    /// block: the page opens with the row's parent selected and
    /// centred, and any folded ancestor opened (a write, through
    /// `outl_actions::unfold_ancestors`).
    ///
    /// The capability half of `Action::OpenBacklinkContext`: the action
    /// is the chord (`g o`, TUI and desktop), this is the gesture every
    /// client has: the TUI's `g o`, the desktop's click or `Enter` on
    /// the breadcrumb, mobile's tap on it. It is what the TUI's
    /// `BacklinkInlineEdit` row used to be `Partial` for: nothing in
    /// its panel opened the source page.
    BacklinkOpenContext,

    /// Narrowing the backlinks to a page by the pages, tags and words
    /// they cite: include and exclude chips, matched on the cited block,
    /// its subtree and the page it lives on
    /// (`outl_actions::backlinks_filter`).
    ///
    /// A capability and not an `Action` on purpose. No chord reaches it
    /// (it is a button in the Backlinks header and a popover), and
    /// `Action::ToggleBacklinks` covers folding the section, which is a
    /// different fact. Recording this one there would be two catalogs
    /// disagreeing about one thing.
    ///
    /// The filter is saved per page and synced through the op log
    /// (RFC 0683), so a filter set on one device shows on the others. It
    /// applies to direct backlinks only: the namespace mentions stay
    /// unfiltered. The desktop edits it; the phone shows it and removes a
    /// clause (`Partial`); the terminal does not apply it.
    BacklinkFilter,

    /// Listing the blocks that name a page without linking it, and
    /// turning a mention into a link.
    UnlinkedReferences,

    /// Turning the selected block into a blockquote, or back, in one
    /// gesture — without typing the `"> "` marker.
    ///
    /// **Not about rendering one.** Every client draws a quoted block
    /// with its own chrome (`split_quote` / `stripQuoteFromTokens` are
    /// shared), so a row about the visual would say nothing. This row
    /// is only whether the client has something that *writes* the
    /// marker for you. That is the half `toggle_quote` owns — and the
    /// half that normalises `"> TODO foo"` into the canonical
    /// `"TODO > foo"` on the way through, so an externally authored
    /// block comes back in order.
    ///
    /// A capability and not an [`crate::Action`] because the catalog's
    /// `support()` match and `defaults.rs` both sit at their file-size
    /// baseline, so no chord can be declared for it yet — and a chord
    /// is not what any client reaches it by today. The desktop's and
    /// mobile's route is the inline `/` menu, which takes rows that are
    /// not actions (`/upload`, `/date-today`) by the same sentinel it
    /// uses here.
    ///
    /// The lesser state names the route that exists rather than
    /// apologising: `> ` at the front of the block is still a quote on
    /// every client, and it is the same text this writes.
    BlockquoteToggle,

    /// Pasting a URL while text is selected in a block's editor, which
    /// wraps the selection as `[text](url)` instead of replacing it.
    ///
    /// A paste gesture, not [`crate::Action::InsertLink`] (`Cmd+K`):
    /// that one is a chord that asks for the link, this one fires from
    /// the clipboard with no chord at all, so the two are different
    /// facts and tracked in different catalogs.
    PasteUrlOverSelection,

    /// Pressing on one block and dragging the pointer across others to
    /// select them as one range, the same range Visual mode holds.
    ///
    /// Inside a single block the drag still selects text. Only crossing
    /// a block's edge turns it into a block range, so copying a phrase
    /// out of a block keeps working. Not about *what* a range can do
    /// once selected: copy, delete, indent and move are `Action` rows.
    DragToSelectBlocks,

    /// Changing how large the outline's text is drawn.
    ///
    /// Who owns the setting differs by client, and that is the point of
    /// the row: on a phone it is the system text size (Dynamic Type,
    /// Android font scale), on the desktop it is outl's own Settings,
    /// and in a terminal it is the terminal's font, which outl never
    /// sees.
    TextSize,

    /// Copying one link's address, one `[[ref]]` or one `#tag` on its
    /// own, without the block around it.
    ///
    /// Opening one is `Action::OpenRefUnderCursor`, which every client
    /// has. This row is the copy, which only the desktop's right-click
    /// menu offers.
    CopyInlineTarget,

    /// Opening an image in a block full screen to zoom and pan it.
    ImageViewer,

    /// Scrolling past the end of a journal day continues into the
    /// previous days that have something written.
    JournalStream,

    /// Showing why the workspace failed to open at launch, and
    /// recovering from it in-app: retry the same folder, or pick
    /// another one (issue #717).
    ///
    /// The reason is the half every client owes the user. The recovery
    /// is the half that depends on who owns the process: a client that
    /// can re-run its opener (desktop) offers both buttons, one that
    /// cannot (mobile's root is fixed, the terminal exits) can only say
    /// why and what to do next.
    RecoverFailedWorkspaceOpen,
    /// A plugin's own rendering of a page whose `type::` it declares a
    /// view for, in place of the outline. Desktop and mobile draw the
    /// rich (HTML) and the text kind; the terminal draws the text kind
    /// only. The chord that flips it on the terminal is
    /// `Action::TogglePluginPageView`; this row is the capability.
    PluginPageView,

    /// A third-party writing assistant (LanguageTool, Grammarly) can
    /// read the text of the block being edited and correct it in place.
    ///
    /// On the desktop that works through the macOS Accessibility API,
    /// so it is the assistant's reach into the app that counts, not a
    /// feature of the app. On mobile the keyboard does the job; a
    /// terminal exposes no text field at all.
    WritingAssistants,
}

impl Capability {
    /// Every variant, for exhaustive iteration in tests and in the
    /// parity table generator.
    ///
    /// Kept in step with the enum by `all_matches_the_enum` in this
    /// module's tests: a variant missing here is a variant every
    /// coverage test and the parity table would silently skip — the
    /// same "nothing fails, the gap just goes unrecorded" shape this
    /// list exists to close (see `Action::ALL`'s identical contract).
    pub const ALL: &'static [Capability] = &[
        Capability::PageHistory,
        Capability::PageRename,
        Capability::PageMerge,
        Capability::PluginMarketplace,
        Capability::Calendar,
        Capability::Templates,
        Capability::Assets,
        Capability::PeerPairing,
        Capability::ReminderNotificationActions,
        Capability::NestedPages,
        Capability::ToolbarOrderLock,
        Capability::ToolbarCustomization,
        Capability::OpenExternalFile,
        Capability::TableRendering,
        Capability::Trash,
        Capability::AutomaticBackups,
        Capability::QuickCapture,
        Capability::CaptureOutsideTheApp,
        Capability::TaskList,
        Capability::TaskSubtasks,
        Capability::DiagramRendering,
        Capability::SlashCommandMenu,
        Capability::SlashDatePicker,
        Capability::CrashReportingOptOut,
        Capability::CrashReportingDisclosure,
        Capability::AboutAndSupport,
        Capability::PageEmbed,
        Capability::BacklinkInlineEdit,
        Capability::BacklinkOpenContext,
        Capability::BacklinkFilter,
        Capability::UnlinkedReferences,
        Capability::BlockquoteToggle,
        Capability::PasteUrlOverSelection,
        Capability::DragToSelectBlocks,
        Capability::TextSize,
        Capability::CopyInlineTarget,
        Capability::ImageViewer,
        Capability::JournalStream,
        Capability::RecoverFailedWorkspaceOpen,
        Capability::PluginPageView,
        Capability::WritingAssistants,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bumped together with a new variant. The `name` match below is
    /// what makes forgetting impossible: it will not compile once a
    /// new variant exists until this function's `match` grows an arm
    /// for it too.
    const EXPECTED_41: usize = 41;

    fn name(cap: Capability) -> &'static str {
        match cap {
            Capability::PageHistory => "PageHistory",
            Capability::PageRename => "PageRename",
            Capability::PageMerge => "PageMerge",
            Capability::PluginMarketplace => "PluginMarketplace",
            Capability::Calendar => "Calendar",
            Capability::Templates => "Templates",
            Capability::Assets => "Assets",
            Capability::PeerPairing => "PeerPairing",
            Capability::ReminderNotificationActions => "ReminderNotificationActions",
            Capability::NestedPages => "NestedPages",
            Capability::ToolbarOrderLock => "ToolbarOrderLock",
            Capability::ToolbarCustomization => "ToolbarCustomization",
            Capability::OpenExternalFile => "OpenExternalFile",
            Capability::TableRendering => "TableRendering",
            Capability::Trash => "Trash",
            Capability::AutomaticBackups => "AutomaticBackups",
            Capability::QuickCapture => "QuickCapture",
            Capability::CaptureOutsideTheApp => "CaptureOutsideTheApp",
            Capability::TaskList => "TaskList",
            Capability::TaskSubtasks => "TaskSubtasks",
            Capability::DiagramRendering => "DiagramRendering",
            Capability::SlashCommandMenu => "SlashCommandMenu",
            Capability::SlashDatePicker => "SlashDatePicker",
            Capability::CrashReportingOptOut => "CrashReportingOptOut",
            Capability::CrashReportingDisclosure => "CrashReportingDisclosure",
            Capability::AboutAndSupport => "AboutAndSupport",
            Capability::PageEmbed => "PageEmbed",
            Capability::BacklinkInlineEdit => "BacklinkInlineEdit",
            Capability::BacklinkOpenContext => "BacklinkOpenContext",
            Capability::BacklinkFilter => "BacklinkFilter",
            Capability::UnlinkedReferences => "UnlinkedReferences",
            Capability::BlockquoteToggle => "BlockquoteToggle",
            Capability::PasteUrlOverSelection => "PasteUrlOverSelection",
            Capability::DragToSelectBlocks => "DragToSelectBlocks",
            Capability::TextSize => "TextSize",
            Capability::CopyInlineTarget => "CopyInlineTarget",
            Capability::ImageViewer => "ImageViewer",
            Capability::JournalStream => "JournalStream",
            Capability::RecoverFailedWorkspaceOpen => "RecoverFailedWorkspaceOpen",
            Capability::PluginPageView => "PluginPageView",
            Capability::WritingAssistants => "WritingAssistants",
        }
    }

    #[test]
    fn all_matches_the_enum() {
        let names: Vec<_> = Capability::ALL.iter().map(|c| name(*c)).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            names.len(),
            "Capability::ALL lists the same variant twice",
        );
        assert_eq!(
            names.len(),
            EXPECTED_41,
            "Capability::ALL has {} entries but the enum has {EXPECTED_41} variants \
             : add the new variant to Capability::ALL (and bump EXPECTED_41)",
            names.len(),
        );
    }
}
