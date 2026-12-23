//! Keeps [`Action::ALL`] in step with the enum. Split out of
//! `action.rs` to keep that file under the 600-line ratchet.

use crate::action::Action;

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
        Action::CycleRegionFocus => "CycleRegionFocus",
        Action::ToggleBacklinks => "ToggleBacklinks",
        Action::ToggleUnlinkedReferences => "ToggleUnlinkedReferences",
        Action::OpenSettings => "OpenSettings",
        Action::QuickCapture => "QuickCapture",
        Action::ExportMarkdown => "ExportMarkdown",
        Action::ImportWorkspace => "ImportWorkspace",
        Action::ToggleFocusMode => "ToggleFocusMode",
        Action::OpenGraphView => "OpenGraphView",
        Action::OpenLocalGraph => "OpenLocalGraph",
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
        Action::OpenBlockRefs => "OpenBlockRefs",
        Action::InsertRemind => "InsertRemind",
        Action::InsertRemindNag => "InsertRemindNag",
        Action::OpenReminders => "OpenReminders",
        Action::OpenTaskList => "OpenTaskList",
        Action::SnoozeReminder => "SnoozeReminder",
        Action::AddProperty => "AddProperty",
        Action::OpenProperties => "OpenProperties",
        Action::TogglePin => "TogglePin",
        Action::TogglePluginPageView => "TogglePluginPageView",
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
const EXPECTED_VARIANTS: usize = 99;
