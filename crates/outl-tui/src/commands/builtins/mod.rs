//! Built-in slash / palette commands.
//!
//! Each command is a small struct implementing the `SlashCommand`
//! trait from the parent `commands` module. They're grouped into
//! sibling modules by concern so this file stays a glance-able index:
//!
//! - `page`: block / page property mutations, including `pin`, `merge` and `rename`
//! - `workspace` — navigation, save, reload, help, quit, open
//! - `exec` — search overlay, code-block runner, theme swap
//! - `dates` — date / time / ISO / week-tag inserters
//!
//! Adding a new command:
//!
//! 1. Drop the `pub struct FooCommand;` + `impl SlashCommand for FooCommand` in the
//!    appropriate sibling (or create a new sibling if it's a fresh concern).
//! 2. Register it below in `register_all`.
//!
//! Convention:
//!
//! - `name()` is lowercase, single word.
//! - `description()` is one short sentence in present-tense English.
//! - Args-less commands (`needs_args = false`) usually toggle UI or
//!   navigate. They run immediately from `/` without a second prompt.
//! - Arg-taking commands explain expected format in `description`.
#![allow(missing_docs)]

mod asset;
mod dates;
mod exec;
mod page;
mod refer;
mod template;
mod workspace;

use super::CommandRegistry;
use outl_shortcuts::Action;

use asset::UploadCommand;
use dates::all as date_commands;
use exec::{FindInPageCommand, RunCommand, SearchCommand, ThemeCommand};
use page::{MergeCommand, PinCommand, PropBlockCommand, PropPageCommand, RenameCommand};
use refer::{ReferCommand, ReferEmbedCommand};
use template::TemplateCommand;
use workspace::{
    DayFromTodayCommand, HelpCommand, OpenCommand, PluginSettingsCommand, QuitCommand,
    RefreshCommand, SyncCommand, TodayCommand, TrashCommand, WriteCommand,
};

/// Hook for `super::CommandRegistry::with_builtins`.
pub(super) fn register_all(reg: &mut CommandRegistry) {
    // page: properties, the pinned toggle, merge and rename
    reg.register(PropBlockCommand);
    reg.register(PropPageCommand);
    reg.register(PinCommand);
    reg.register(MergeCommand);
    reg.register(RenameCommand);

    // workspace — chrome verbs
    reg.register(TodayCommand);
    reg.register(DayFromTodayCommand(Action::OpenYesterday));
    reg.register(DayFromTodayCommand(Action::OpenTomorrow));
    reg.register(RefreshCommand);
    reg.register(WriteCommand);
    reg.register(HelpCommand);
    reg.register(QuitCommand);
    reg.register(OpenCommand);
    reg.register(PluginSettingsCommand);
    reg.register(SyncCommand);
    reg.register(TrashCommand);

    // exec — side-effecting actions
    reg.register(SearchCommand);
    reg.register(FindInPageCommand);
    reg.register(RunCommand);
    reg.register(ThemeCommand);

    // refer — capture block ref / embed handles
    reg.register(ReferCommand);
    reg.register(ReferEmbedCommand);

    // template — instantiate structural templates
    reg.register(TemplateCommand);

    // asset — upload a file and insert its link
    reg.register(UploadCommand);

    // dates — Insert-mode inserters, one per `outl_actions::insert`
    // entry. The catalog owns the names and the text they produce, so
    // every client answers `/date-today` with the same string; the
    // slash dispatcher reads `inserts_inline()` to skip
    // `commit_insert()` and write straight into the live buffer.
    for command in date_commands() {
        reg.register(command);
    }
}
