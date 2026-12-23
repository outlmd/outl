//! Tauri command surface for `outl-mobile`.
//!
//! Split by responsibility so the file-size guard stays happy and
//! each module has one job:
//!
//! - [`workspace`] — reload + workspace stats.
//! - [`page`] — open / navigate pages and journals, search.
//! - [`block`] — every block mutation (create, edit, todo, indent,
//!   move, paste, collapsed).
//! - [`exec`] — `run_code_block` Tauri shim over `outl_actions::exec`.
//! - [`history`] — undo / redo of committed block mutations, thin
//!   wrappers over `outl_tauri_shared::commands::history` (RFC 0254
//!   phase 1 — previously desktop-only).
//! - [`theme`] — thin wrappers over `outl_tauri_shared::commands::theme`.
//! - [`bg_windows`] — the background-window log Settings reads (mobile only).
//! - [`link_append`] — the three `deep_link_append_*` commands behind an
//!   `outl://daily/…?append=…` link.
//! - [`export_share`] — hand an export zip to the iOS share sheet (mobile only).
//!
//! Every command is re-exported at this level so
//! `tauri::generate_handler!` in `lib.rs` doesn't have to know about
//! the file split.

pub(crate) mod asset;
pub(crate) mod backlink_filter;
pub(crate) mod bg_windows;
pub(crate) mod block;
pub(crate) mod boot;
pub(crate) mod capture;
pub(crate) mod editor;
pub(crate) mod exec;
pub(crate) mod export_share;
pub(crate) mod graph;
pub(crate) mod history;
pub(crate) mod insert;
pub(crate) mod journal_stream;
pub(crate) mod link_append;
pub(crate) mod open_with;
pub(crate) mod overview;
pub(crate) mod page;
pub(crate) mod peers;
pub(crate) mod plugin;
pub(crate) mod property;
pub(crate) mod reminders;
pub(crate) mod shortcuts;
pub(crate) mod telemetry;
pub(crate) mod template;
pub(crate) mod theme;
pub(crate) mod timeline;
pub(crate) mod trash;
pub(crate) mod unlinked_references;
pub(crate) mod view_prefs;
pub(crate) mod workspace;

pub(crate) use asset::*;
pub(crate) use backlink_filter::*;
pub(crate) use bg_windows::*;
pub(crate) use block::*;
pub(crate) use boot::*;
pub(crate) use capture::*;
pub(crate) use editor::*;
pub(crate) use exec::*;
pub(crate) use export_share::*;
pub(crate) use graph::*;
pub(crate) use history::*;
pub(crate) use insert::*;
pub(crate) use journal_stream::*;
pub(crate) use link_append::*;
pub(crate) use open_with::*;
pub(crate) use overview::*;
pub(crate) use page::*;
pub(crate) use peers::*;
pub(crate) use plugin::*;
pub(crate) use property::*;
pub(crate) use reminders::*;
pub(crate) use shortcuts::*;
pub(crate) use telemetry::*;
pub(crate) use template::*;
pub(crate) use theme::*;
pub(crate) use timeline::*;
pub(crate) use trash::*;
pub(crate) use unlinked_references::*;
pub(crate) use view_prefs::*;
pub(crate) use workspace::*;
