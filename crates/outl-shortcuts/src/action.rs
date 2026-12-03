//! Every named editor operation outl can perform in response to a
//! key chord. Adding a variant is a coordinated change: each client
//! must learn to dispatch it (TUI: a method on `App`; desktop: a
//! JS handler that calls the right Tauri command).
//!
//! Variants are grouped by intent — chrome, navigation, editing,
//! visual / range, code execution — so the help overlay can list
//! them in sensible sections.

use serde::{Deserialize, Serialize};

/// Tagged union of every action the binding catalog can resolve to.
///
/// `#[serde(tag = "kind")]` keeps the wire format readable
/// (`{"kind":"OpenToday"}`) so the desktop frontend can `switch`
/// on a string discriminant instead of arbitrary indices.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Action {
    // ── chrome ────────────────────────────────────────────────────
    /// Open the picker overlay (Cmd/Ctrl+P).
    OpenPicker,
    /// Open the slash / colon command palette.
    OpenCommandPalette,
    /// Toggle the help overlay.
    ToggleHelp,
    /// Toggle the left sidebar.
    ToggleSidebar,
    /// Toggle the right backlinks panel.
    ToggleBacklinks,
    /// Open the settings modal.
    OpenSettings,
    /// Open the quick capture box: one line into today's journal
    /// without leaving the page on screen.
    QuickCapture,
    /// Copy the workspace out as plain Markdown (`export_markdown`).
    ExportMarkdown,
    /// Fade the chrome and give the outline a reading measure.
    ToggleFocusMode,
    /// Quit the application (TUI: `q q` chord; desktop: `Cmd+Q` via OS).
    Quit,

    // ── navigation ───────────────────────────────────────────────
    /// Open today's journal.
    OpenToday,
    /// Open yesterday's journal.
    ///
    /// Anchored on **today**, unlike [`Action::PrevDay`], which steps
    /// back from whatever journal is open. On a 2020 page `PrevDay`
    /// means 2020; this always means the day before today.
    OpenYesterday,
    /// Open tomorrow's journal. The forward twin of
    /// [`Action::OpenYesterday`], and anchored on today for the same
    /// reason.
    OpenTomorrow,
    /// Open the previous day's journal, from the open journal (from today
    /// on a page).
    PrevDay,
    /// Open the next day's journal.
    NextDay,
    /// `[`: the previous day on a journal with no zoom, else back in the
    /// navigation history. `outl_actions::BracketWalk` decides which.
    NavigateBack,
    /// `]`: the next day on a journal with no zoom, else forward in the
    /// history. A fresh navigation clears what forward would reach.
    NavigateForward,
    /// Selection one block down (in flat DFS order, skipping collapsed subtrees).
    SelectionDown,
    /// Selection one block up.
    SelectionUp,
    /// Open the ref under the cursor (`[[ref]]`, `#tag`, `((blk-…))`).
    /// In Normal mode where the cursor sits on a block, falls through
    /// to "enter Insert at end of block" when there's no ref under cursor.
    OpenRefUnderCursor,

    // ── block structure ──────────────────────────────────────────
    /// Enter Insert at end of current block (TUI `i` / `Enter` on Normal).
    EnterInsert,
    /// Enter Insert at start of current block (TUI `I`).
    EnterInsertAtStart,
    /// Enter Insert one char past the cursor (vim's `a` — "append"). Clamps at
    /// end of buffer so `a` at the last position behaves like `i`.
    EnterInsertAfter,
    /// Enter Insert with the cursor jumped to end of block (vim's `A`).
    EnterInsertAtEnd,
    /// Delete the char under the cursor in Normal mode (vim `x`).
    DeleteCharUnderCursor,
    /// Delete the char before the cursor in Normal mode (vim `X`).
    DeleteCharBeforeCursor,
    /// Delete from cursor to end of block (vim `D` / `d$`).
    DeleteToEndOfBlock,
    /// `D` + enter Insert at the new EOL (vim `C` / `c$`).
    ChangeToEndOfBlock,
    /// Clear the current block's text and enter Insert at column 0
    /// (vim `S` / `cc`).
    SubstituteBlock,
    /// Delete the char under cursor and enter Insert (vim `s` / `xi`).
    SubstituteChar,
    /// Replace the char under the cursor with the next typed char
    /// without entering Insert (vim `r{ch}`). The TUI implements this
    /// via a one-shot "pending input op" — the desktop wires it to a
    /// modal prompt or simply doesn't expose it outside vim_mode.
    ReplaceChar,
    /// Find next occurrence of the next typed char on the current
    /// block, forward (vim `f{ch}`).
    FindCharForward,
    /// Find previous occurrence of the next typed char (vim `F{ch}`).
    FindCharBackward,
    /// Toggle the case of the char under the cursor and advance one
    /// position (vim `~`).
    ToggleCharCase,
    /// Move the cursor to the end of the current / next word
    /// (vim `e`). Distinct from `w` which lands at word *start*.
    CursorWordEnd,
    /// Unfold every block on the current page (vim `zR`).
    UnfoldAll,
    /// Fold every block on the current page (vim `zM`).
    FoldAll,
    /// Center the viewport vertically on the selected block
    /// (vim `zz`).
    CenterViewport,
    /// Zoom in: make the selected block the root of the outline view,
    /// hiding everything outside its subtree (vim `z i`; desktop
    /// `Cmd/Ctrl+Shift+]`). Pure local view state — never an `Op`.
    ZoomIn,
    /// Zoom out: pop one level back up the zoom stack toward the full
    /// page (vim `z o`; desktop `Cmd/Ctrl+Shift+[`).
    ZoomOut,
    /// Search the workspace for the word under cursor, forward
    /// (vim `*`). `n` / `N` then walk through the results.
    SearchWordForward,
    /// Same as `SearchWordForward` but backward (vim `#`).
    SearchWordBackward,
    /// Find text in the open page: a query bar that selects each
    /// occurrence in turn (`Cmd+F`). Unlike the workspace
    /// search above, it never leaves the page.
    FindInPage,
    /// Re-enter Visual mode at the last captured range (vim `gv`).
    ReselectLastVisual,
    /// Indent every block in the Visual range (vim `>` in Visual).
    IndentVisualRange,
    /// Outdent every block in the Visual range (vim `<` in Visual).
    OutdentVisualRange,
    /// Select every visible block as one Visual range (`Cmd/Ctrl+A`
    /// outside a block editor).
    SelectAllBlocks,
    /// New block below + Insert (TUI `o`; desktop `Enter` in Insert).
    NewBlockBelow,
    /// New block above + Insert (TUI `O`).
    NewBlockAbove,
    /// Indent the current block (`Tab`).
    IndentBlock,
    /// Outdent the current block (`Shift-Tab`).
    OutdentBlock,
    /// Move the current block up among its siblings.
    MoveBlockUp,
    /// Move the current block down.
    MoveBlockDown,
    /// Delete the current block (TUI `d d` chord; desktop `Backspace` on empty).
    DeleteBlock,
    /// Fold / unfold the current block.
    ToggleCollapsed,
    /// Cycle task state (none → TODO → DOING → DONE → none).
    ToggleTodo,
    /// Mark the current block DONE outright, rather than stepping one
    /// state at a time like [`Action::ToggleTodo`]. Idempotent from any
    /// starting state (plain, `TODO`, or already `DONE`). On a
    /// query-result embed row (`!((blk-…))`) the TUI marks the **source**
    /// block done, never prefixing the token; desktop refuses the row
    /// with a pointer to the source until embed resolution lands there.
    /// The "finish this task" gesture distinct from the cycle.
    MarkDone,
    /// Copy the current block's `((blk-…))` ref handle to clipboard.
    CopyBlockRef,
    /// Copy the current block's `!((blk-…))` **embed** token to the
    /// clipboard — the same block, spelled so a reader expands it
    /// inline instead of linking to it.
    ///
    /// The TUI has shipped this as `/refer-embed` since the ref
    /// command existed, and it was the one built-in whose `name()`
    /// was a bare string literal instead of [`crate::command_name`].
    /// So it had no row here, no verdict from any client, and no line
    /// in the parity doc: a capability nobody had recorded was
    /// missing, which is the state invariant 12 exists to end. It
    /// carries no chord — `y r` has the ref, and the embed is reached
    /// by name and by the GUI clients' block menu.
    CopyBlockEmbed,

    // ── page operations ──────────────────────────────────────────
    //
    // Page-level actions that act on the page as a whole rather than
    // an individual block. Wired through the shared `(chord, action)`
    // catalog so every client agrees on the spelling: `g d` (Normal
    // mode, "go delete") is the canonical chord, mirroring the
    // `g<action>` family (`g j`, `g x`, `g p`). Desktop also exposes
    // it via the sidebar hover `×` button; mobile via long-press in
    // the page switcher (no chord consumed). Each client confirms
    // before invoking the underlying `outl_actions::page::delete`.
    /// Delete the focused page. When the sidebar has focus (TUI), the
    /// highlighted row is the target; otherwise the current page.
    /// Each client asks for confirmation before invoking
    /// `outl_actions::page::delete`.
    DeletePage,

    /// From a backlink row, open the page the citing block lives on, with
    /// the selection on the row's parent block (the block named by the
    /// breadcrumb above it) and any fold in the way opened.
    ///
    /// Chord `g o` ("go origin") on the desktop and the TUI, acting on
    /// the backlink row under the cursor even when its breadcrumb is
    /// hidden by `sameCrumbTrail`. Mobile has no chords; the tap on the
    /// breadcrumb is its way in, so this row is `Missing` there with
    /// that sentence. The fold is opened by
    /// `outl_actions::unfold_ancestors`, the one owner, which writes
    /// `SetCollapsed` only for blocks that are actually folded.
    OpenBacklinkContext,

    // ── reminders (`remind::`) ───────────────────────────────────
    //
    // Authoring the rule and inspecting the schedule are chorded on
    // every client; *delivering* the notification is per-OS and never
    // a chord. Every client delivers, the TUI included (OSC 9 plus a
    // toast on its event-loop tick). What a terminal session can't do
    // is deliver while it's closed, having no background presence.
    /// Insert a `remind:: ` skeleton as a property of the selected
    /// block and put the cursor after it, ready to type a time.
    InsertRemind,
    /// Insert the "nag me" preset — `remind:: now every 1h until DONE`
    /// — in one chord, for the TODO you must not drop today.
    InsertRemindNag,
    /// Open the Reminders surface: every block in the workspace with a
    /// `remind::`, grouped by next fire. TUI overlay, desktop modal,
    /// mobile tab.
    OpenReminders,
    /// Open the task list: the workspace's open `TODO` / `DOING`
    /// blocks, grouped by page — the first 200, with the uncapped
    /// count shown. Desktop modal, mobile Tasks tab.
    /// The TUI answers the same question with a `query` block.
    OpenTaskList,
    /// Snooze the selected reminder by one hour
    /// (`Op::SnoozeRemind`, so it silences every device).
    SnoozeReminder,

    // ── properties (`key:: value`) ───────────────────────────────
    //
    // `remind::` above is one property with its own chords; this is
    // the generic door. Creating the *first* property on a block was
    // impossible in both GUI clients (issue #13) — you could edit a
    // chip that already existed and nothing more.
    /// Open a blank property editor on the selected block: an empty
    /// key field (completing from the workspace's key catalogue) and
    /// an empty value.
    AddProperty,
    /// Open the property editor for the selected block: every
    /// `key:: value` already on it, plus the affordances to add,
    /// change and remove one.
    ///
    /// Distinct from [`Action::AddProperty`], which skips straight to
    /// a blank pair. The TUI needs both doors because its overlay is
    /// list-first (`g p` lists, `o` inside adds); a client whose
    /// property surface is always visible (the desktop's chip row) may
    /// reasonably bind only `AddProperty`.
    OpenProperties,
    /// Toggle `pinned:: true` on the current page.
    ///
    /// TUI-only today. It lives in the catalog because it holds a
    /// chord (`g P`) in the `g<action>` family, and a chord outside
    /// the catalog is a chord the duplicate-detection test cannot see
    /// — which is how it ended up colliding with `g p` in the first
    /// place.
    TogglePin,

    // ── block clipboard (view-mode cut / copy / paste of a block) ─
    //
    // These act on a whole block + its subtree while the user is in
    // view (Normal) mode — distinct from the OS-native text cut /
    // copy / paste that fires inside a block editor (Insert mode).
    /// Cut the selected block + subtree to the block clipboard,
    /// marked to **move by id** (desktop `Cmd+X` in view mode). The
    /// matching paste emits a single `Op::Move`, so the block keeps
    /// its identity and every `((blk-…))` ref / backlink stays valid.
    CutBlock,
    /// Copy the selected block + subtree to the block clipboard as
    /// markdown (desktop `Cmd+C` in view mode). The matching paste
    /// duplicates the subtree with fresh ids.
    CopyBlock,
    /// Paste the block clipboard as the sibling after the selected
    /// block (desktop `Cmd+V` in view mode). A cut clipboard moves
    /// the original node; a copy clipboard duplicates it.
    PasteBlock,
    /// Paste the **system** clipboard as blocks after the selected one
    /// (vim `p`). Distinct from [`Action::PasteBlock`], which reads
    /// outl's own cut register first: this one always reads the OS
    /// clipboard, so text copied in another app lands as an outline.
    PasteClipboard,

    // ── insert-mode commits ──────────────────────────────────────
    /// Commit in-flight edit and leave Insert mode (`Esc`).
    ExitInsert,
    /// Commit + new block below + continue editing (`Enter` in Insert).
    CommitAndContinue,
    /// Backspace on an empty block deletes the block (desktop in Insert).
    DeleteEmptyBlock,

    // ── visual / range ───────────────────────────────────────────
    /// Enter Visual mode (TUI `v`).
    EnterVisual,
    /// Yank the currently selected block to the register (vim `yy` / `Y`).
    YankCurrentBlock,
    /// Yank the visual range to register.
    YankRange,
    /// Delete the visual range.
    DeleteRange,
    /// Extend (or start, from Normal mode) the selection one block down.
    /// The non-vim multi-select entry: `Shift+Down` anchors at the
    /// current block if no range is active, then grows it downward.
    SelectRangeDown,
    /// Extend (or start) the selection one block up (`Shift+Up`).
    SelectRangeUp,
    /// Move every block in the Visual range up among its siblings.
    MoveVisualRangeUp,
    /// Move every block in the Visual range down among its siblings.
    MoveVisualRangeDown,

    // ── code execution ───────────────────────────────────────────
    /// Run the code block under the cursor through `outl-exec`.
    RunCodeBlock,

    // ── inline markdown wrappers (Insert mode only) ──────────────
    //
    // These mirror the conventions every popular markdown editor
    // ships (Notion, Obsidian, Discord, Slack): chord wraps the
    // active textarea selection, or inserts the delimiter pair
    // around the caret. The handler accesses `document.activeElement`
    // — it does not need the workspace.
    /// Wrap selection (or insert empty pair) with `**bold**`.
    WrapBold,
    /// Wrap with `_italic_` (outl's canonical italic delimiter; the
    /// parser also accepts `*…*` for compatibility with mainstream
    /// markdown, but new content uses underscores).
    WrapItalic,
    /// Wrap with `` `code` ``.
    WrapCode,
    /// Wrap with `~~strike~~`.
    WrapStrike,
    /// Wrap selection as the label of `[label](url)` and select
    /// `url` for the user to type the destination into.
    InsertLink,

    // ── undo / redo ──────────────────────────────────────────────
    /// Undo the last mutation (`u` in TUI Normal; `Cmd+Z` desktop).
    Undo,
    /// Redo (`Ctrl+R` in TUI Normal; `Cmd+Shift+Z` desktop).
    Redo,
}

impl Action {
    /// Every variant in the catalog, in declaration order.
    ///
    /// Kept in step with the enum by `all_matches_the_enum` in this
    /// module's tests: a variant missing here is a variant the parity
    /// table and every coverage test would silently skip, which is
    /// the same "nothing fails, the gap just goes unrecorded" shape
    /// this list exists to close.
    pub const ALL: &'static [Action] = &[
        Action::OpenPicker,
        Action::OpenCommandPalette,
        Action::ToggleHelp,
        Action::ToggleSidebar,
        Action::ToggleBacklinks,
        Action::OpenSettings,
        Action::QuickCapture,
        Action::ExportMarkdown,
        Action::ToggleFocusMode,
        Action::Quit,
        Action::OpenToday,
        Action::OpenYesterday,
        Action::OpenTomorrow,
        Action::PrevDay,
        Action::NextDay,
        Action::NavigateBack,
        Action::NavigateForward,
        Action::SelectionDown,
        Action::SelectionUp,
        Action::OpenRefUnderCursor,
        Action::EnterInsert,
        Action::EnterInsertAtStart,
        Action::EnterInsertAfter,
        Action::EnterInsertAtEnd,
        Action::DeleteCharUnderCursor,
        Action::DeleteCharBeforeCursor,
        Action::DeleteToEndOfBlock,
        Action::ChangeToEndOfBlock,
        Action::SubstituteBlock,
        Action::SubstituteChar,
        Action::ReplaceChar,
        Action::FindCharForward,
        Action::FindCharBackward,
        Action::ToggleCharCase,
        Action::CursorWordEnd,
        Action::UnfoldAll,
        Action::FoldAll,
        Action::CenterViewport,
        Action::ZoomIn,
        Action::ZoomOut,
        Action::SearchWordForward,
        Action::SearchWordBackward,
        Action::FindInPage,
        Action::ReselectLastVisual,
        Action::IndentVisualRange,
        Action::OutdentVisualRange,
        Action::SelectAllBlocks,
        Action::NewBlockBelow,
        Action::NewBlockAbove,
        Action::IndentBlock,
        Action::OutdentBlock,
        Action::MoveBlockUp,
        Action::MoveBlockDown,
        Action::DeleteBlock,
        Action::ToggleCollapsed,
        Action::ToggleTodo,
        Action::MarkDone,
        Action::CopyBlockRef,
        Action::CopyBlockEmbed,
        Action::DeletePage,
        Action::OpenBacklinkContext,
        Action::InsertRemind,
        Action::InsertRemindNag,
        Action::OpenReminders,
        Action::OpenTaskList,
        Action::SnoozeReminder,
        Action::AddProperty,
        Action::OpenProperties,
        Action::TogglePin,
        Action::CutBlock,
        Action::CopyBlock,
        Action::PasteBlock,
        Action::PasteClipboard,
        Action::ExitInsert,
        Action::CommitAndContinue,
        Action::DeleteEmptyBlock,
        Action::EnterVisual,
        Action::YankCurrentBlock,
        Action::YankRange,
        Action::DeleteRange,
        Action::SelectRangeDown,
        Action::SelectRangeUp,
        Action::MoveVisualRangeUp,
        Action::MoveVisualRangeDown,
        Action::RunCodeBlock,
        Action::WrapBold,
        Action::WrapItalic,
        Action::WrapCode,
        Action::WrapStrike,
        Action::InsertLink,
        Action::Undo,
        Action::Redo,
    ];
}

#[cfg(test)]
mod all_tests {
    use super::Action;

    /// Exhaustive by construction: a new [`Action`] variant fails to
    /// compile here until it is named, and naming it is what the
    /// assertion below then checks against [`Action::ALL`].
    ///
    /// Two lists is one more than ideal, but the alternative is a
    /// derive macro dependency in a crate the mobile IPA links, and
    /// this is the cheaper half of that trade.
    fn name(a: Action) -> &'static str {
        match a {
            Action::OpenPicker => "OpenPicker",
            Action::OpenCommandPalette => "OpenCommandPalette",
            Action::ToggleHelp => "ToggleHelp",
            Action::ToggleSidebar => "ToggleSidebar",
            Action::ToggleBacklinks => "ToggleBacklinks",
            Action::OpenSettings => "OpenSettings",
            Action::QuickCapture => "QuickCapture",
            Action::ExportMarkdown => "ExportMarkdown",
            Action::ToggleFocusMode => "ToggleFocusMode",
            Action::Quit => "Quit",
            Action::OpenToday => "OpenToday",
            Action::OpenYesterday => "OpenYesterday",
            Action::OpenTomorrow => "OpenTomorrow",
            Action::PrevDay => "PrevDay",
            Action::NextDay => "NextDay",
            Action::NavigateBack => "NavigateBack",
            Action::NavigateForward => "NavigateForward",
            Action::SelectionDown => "SelectionDown",
            Action::SelectionUp => "SelectionUp",
            Action::OpenRefUnderCursor => "OpenRefUnderCursor",
            Action::EnterInsert => "EnterInsert",
            Action::EnterInsertAtStart => "EnterInsertAtStart",
            Action::EnterInsertAfter => "EnterInsertAfter",
            Action::EnterInsertAtEnd => "EnterInsertAtEnd",
            Action::DeleteCharUnderCursor => "DeleteCharUnderCursor",
            Action::DeleteCharBeforeCursor => "DeleteCharBeforeCursor",
            Action::DeleteToEndOfBlock => "DeleteToEndOfBlock",
            Action::ChangeToEndOfBlock => "ChangeToEndOfBlock",
            Action::SubstituteBlock => "SubstituteBlock",
            Action::SubstituteChar => "SubstituteChar",
            Action::ReplaceChar => "ReplaceChar",
            Action::FindCharForward => "FindCharForward",
            Action::FindCharBackward => "FindCharBackward",
            Action::ToggleCharCase => "ToggleCharCase",
            Action::CursorWordEnd => "CursorWordEnd",
            Action::UnfoldAll => "UnfoldAll",
            Action::FoldAll => "FoldAll",
            Action::CenterViewport => "CenterViewport",
            Action::ZoomIn => "ZoomIn",
            Action::ZoomOut => "ZoomOut",
            Action::SearchWordForward => "SearchWordForward",
            Action::SearchWordBackward => "SearchWordBackward",
            Action::FindInPage => "FindInPage",
            Action::ReselectLastVisual => "ReselectLastVisual",
            Action::IndentVisualRange => "IndentVisualRange",
            Action::OutdentVisualRange => "OutdentVisualRange",
            Action::SelectAllBlocks => "SelectAllBlocks",
            Action::NewBlockBelow => "NewBlockBelow",
            Action::NewBlockAbove => "NewBlockAbove",
            Action::IndentBlock => "IndentBlock",
            Action::OutdentBlock => "OutdentBlock",
            Action::MoveBlockUp => "MoveBlockUp",
            Action::MoveBlockDown => "MoveBlockDown",
            Action::DeleteBlock => "DeleteBlock",
            Action::ToggleCollapsed => "ToggleCollapsed",
            Action::ToggleTodo => "ToggleTodo",
            Action::MarkDone => "MarkDone",
            Action::CopyBlockRef => "CopyBlockRef",
            Action::CopyBlockEmbed => "CopyBlockEmbed",
            Action::DeletePage => "DeletePage",
            Action::OpenBacklinkContext => "OpenBacklinkContext",
            Action::InsertRemind => "InsertRemind",
            Action::InsertRemindNag => "InsertRemindNag",
            Action::OpenReminders => "OpenReminders",
            Action::OpenTaskList => "OpenTaskList",
            Action::SnoozeReminder => "SnoozeReminder",
            Action::AddProperty => "AddProperty",
            Action::OpenProperties => "OpenProperties",
            Action::TogglePin => "TogglePin",
            Action::CutBlock => "CutBlock",
            Action::CopyBlock => "CopyBlock",
            Action::PasteBlock => "PasteBlock",
            Action::PasteClipboard => "PasteClipboard",
            Action::ExitInsert => "ExitInsert",
            Action::CommitAndContinue => "CommitAndContinue",
            Action::DeleteEmptyBlock => "DeleteEmptyBlock",
            Action::EnterVisual => "EnterVisual",
            Action::YankCurrentBlock => "YankCurrentBlock",
            Action::YankRange => "YankRange",
            Action::DeleteRange => "DeleteRange",
            Action::SelectRangeDown => "SelectRangeDown",
            Action::SelectRangeUp => "SelectRangeUp",
            Action::MoveVisualRangeUp => "MoveVisualRangeUp",
            Action::MoveVisualRangeDown => "MoveVisualRangeDown",
            Action::RunCodeBlock => "RunCodeBlock",
            Action::WrapBold => "WrapBold",
            Action::WrapItalic => "WrapItalic",
            Action::WrapCode => "WrapCode",
            Action::WrapStrike => "WrapStrike",
            Action::InsertLink => "InsertLink",
            Action::Undo => "Undo",
            Action::Redo => "Redo",
        }
    }

    #[test]
    fn all_matches_the_enum() {
        let names: Vec<_> = Action::ALL.iter().map(|a| name(*a)).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            names.len(),
            "Action::ALL lists the same variant twice",
        );
        assert_eq!(
            names.len(),
            EXPECTED_VARIANTS,
            "Action::ALL has {} entries but the enum has {EXPECTED_VARIANTS} variants \
             — add the new variant to Action::ALL (and bump EXPECTED_VARIANTS)",
            names.len(),
        );
    }

    /// Bumped together with a new variant. The `name` match above is
    /// what makes forgetting impossible: it will not compile.
    const EXPECTED_VARIANTS: usize = 92;
}
