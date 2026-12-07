//! Page-scoped builtins: property edits, the `pin` toggle and `merge`.
//!
//! These commands operate on either the current block or the page's
//! top-level properties. They live together because they share the
//! "mutate AST → save → reconcile" code path through `App`.

use anyhow::Result;
use outl_shortcuts::{command_name, Action};

use super::super::SlashCommand;
use crate::state::App;

// ---------------------------------------------------------------------------
// prop-block — add or update a property on the current block
// ---------------------------------------------------------------------------

pub struct PropBlockCommand;
impl SlashCommand for PropBlockCommand {
    fn name(&self) -> &'static str {
        "prop-block"
    }
    fn description(&self) -> &'static str {
        "Set a property on the current block — `prop-block <key> <value>` (empty value deletes)"
    }
    fn needs_args(&self) -> bool {
        true
    }
    fn aliases(&self) -> &'static [&'static str] {
        // `prop` defaults to the block scope — that's the common case.
        &["prop"]
    }
    fn execute(&self, app: &mut App, args: &str) -> Result<bool> {
        let (key, value) = args.split_once(' ').unwrap_or((args, ""));
        let value = value.trim();
        // `/prop oura-date:: x` is how the key is spelled everywhere
        // else, so accept it and store the clean form.
        let key = outl_actions::property::normalize_key(key);
        if let Some(why) = outl_actions::view_prefs::key_rejection_in(&key, false) {
            app.status = why;
            return Ok(false);
        }
        app.set_property_on_current_block(&key, value);
        Ok(false)
    }
}

// ---------------------------------------------------------------------------
// prop-page — add or update a property at page level
// ---------------------------------------------------------------------------

pub struct PropPageCommand;
impl SlashCommand for PropPageCommand {
    fn name(&self) -> &'static str {
        "prop-page"
    }
    fn description(&self) -> &'static str {
        "Set a property on the page itself (`title::`, `icon::`, …) — `prop-page <key> <value>`"
    }
    fn needs_args(&self) -> bool {
        true
    }
    fn execute(&self, app: &mut App, args: &str) -> Result<bool> {
        let (key, value) = args.split_once(' ').unwrap_or((args, ""));
        let value = value.trim();
        let key = outl_actions::property::normalize_key(key);
        if let Some(why) = outl_actions::property::key_rejection(&key) {
            app.status = why;
            return Ok(false);
        }
        // `title::` goes through the rename, not into the AST — see
        // `App::write_page_property`. The overlay's Page scope is the
        // other door onto this write and they share the one owner.
        if let Err(why) = app.write_page_property(&key, value) {
            app.status = why;
        }
        Ok(false)
    }
}

// ---------------------------------------------------------------------------
// pin — toggle the `pinned::` page property
// ---------------------------------------------------------------------------

pub struct PinCommand;
impl SlashCommand for PinCommand {
    fn name(&self) -> &'static str {
        command_name(Action::TogglePin)
    }
    fn description(&self) -> &'static str {
        "Toggle pinned:: on the current page (shows in sidebar Pinned)"
    }
    fn aliases(&self) -> &'static [&'static str] {
        // `pinned` is a synonym — it reads naturally in the palette
        // ("/pinned" → "is this pinned? toggle it"). We intentionally
        // do NOT alias `unpin`: a command named `unpin` that *toggles*
        // would silently pin an unpinned page, which is surprising.
        // Users wanting the explicit verb get `/pin` either way.
        &["pinned"]
    }
    fn execute(&self, app: &mut App, _args: &str) -> Result<bool> {
        app.toggle_pinned();
        Ok(false)
    }
}

// ---------------------------------------------------------------------------
// merge: fold the current page into another page
// ---------------------------------------------------------------------------

pub struct MergeCommand;
impl SlashCommand for MergeCommand {
    fn name(&self) -> &'static str {
        "merge"
    }
    fn description(&self) -> &'static str {
        "Merge this page into another (asks first, can't be undone here): `merge <page name>`"
    }
    fn needs_args(&self) -> bool {
        true
    }
    fn execute(&self, app: &mut App, args: &str) -> Result<bool> {
        app.arm_page_merge(args);
        Ok(false)
    }
}

// ---------------------------------------------------------------------------
// rename: change what the current page is called
// ---------------------------------------------------------------------------

pub struct RenameCommand;
impl SlashCommand for RenameCommand {
    fn name(&self) -> &'static str {
        "rename"
    }
    fn description(&self) -> &'static str {
        "Rename this page and respell every link to it: `rename <new name>`"
    }
    fn needs_args(&self) -> bool {
        true
    }
    fn execute(&self, app: &mut App, args: &str) -> Result<bool> {
        app.rename_current_page(args)?;
        Ok(false)
    }
}
