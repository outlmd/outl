//! `impl App` blocks, organised by responsibility.
//!
//! Rust accepts as many `impl App { ... }` blocks as you write — they
//! all merge into the same type at link time. We use that to split the
//! ~1.4k LOC of behaviour into single-purpose files:
//!
//! - `lifecycle` — load / save / external-edit polling / `App::new`
//! - `nav` — page/journal jumps, cursor inside a block, selection
//!   between blocks, opening `[[refs]]`
//! - `block` — Insert mode, create / indent / outdent / delete /
//!   move block, TODO cycle
//! - `block_refs`: `g b`: the blocks that cite the selected block
//! - `history` — undo / redo snapshots
//! - `visual` — Visual mode + its delete / indent / outdent
//! - `yank` — yank register, paste after / before
//! - `exec` — run code block under cursor via `outl_exec`
//! - `overlay` — quick switcher, workspace search, command palette
//! - `find` — find in page (`Ctrl+F`): the bar, its preview and its reveal
//! - `autocomplete` — Insert-mode inline `[[`/`#`/`((`/`/`/`@` popup
//! - `properties` — the `g p` property editor overlay
//! - `merge`: `/merge <page>`, fold the open page into another, after a `y/n`
//! - `namespace` — which pages live under the open one (read-only;
//!   `view::namespace` draws what it returns)
//!
//! Anything cross-cutting (constructors, `pub(crate)` free helpers
//! consumed by `input` / `view`) is defined or re-exported here.

pub(crate) mod autocomplete;
pub(crate) mod block;
pub(crate) mod block_refs;
pub(crate) mod collapsed;
pub(crate) mod date_picker;
pub(crate) mod exec;
pub(crate) mod find;
pub(crate) mod history;
pub(crate) mod lifecycle;
pub(crate) mod merge;
pub(crate) mod mouse;
pub(crate) mod namespace;
pub(crate) mod nav;
pub(crate) mod overlay;
pub(crate) mod page_commit;
pub(crate) mod page_rename;
/// The shared `App` fixture for the page-level action tests.
#[cfg(test)]
pub(crate) mod page_test_support;
pub(crate) mod paste;
pub(crate) mod plugin_page_view;
pub(crate) mod plugin_timers;
pub(crate) mod plugins;
pub(crate) mod properties;
pub(crate) mod property_write;
pub(crate) mod reminders;
pub(crate) mod sidebar;
pub(crate) mod slash_in_ref;
pub(crate) mod sync_panel;
pub(crate) mod text_ops;
pub(crate) mod toast;
pub(crate) mod trash;
pub(crate) mod visual;
pub(crate) mod yank;
pub(crate) mod zoom;

/// Parse a stringified [`outl_core::id::NodeId`] back into one.
///
/// The ids this crate reads off a DTO, an outline node or a backlink
/// are `String`s; `NodeId` has no `FromStr`, so the ULID decode lives
/// here once rather than inline at each call site.
pub(crate) fn node_id(s: &str) -> Option<outl_core::id::NodeId> {
    ulid::Ulid::from_string(s).ok().map(outl_core::id::NodeId)
}

// Re-exports for crate-internal consumers in *non-test* code paths.
// `app.rs` tests reach for `cycle_todo_state` / `detect_trigger` /
// `read_page_title` directly via the submodule path — listing them
// here too would warn-as-unused under `--release` / non-test builds.
pub(crate) use block::cycle_todo_inline;
