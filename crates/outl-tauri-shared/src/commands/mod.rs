//! Command **bodies** shared by every GUI client.
//!
//! Each function here is the full implementation of one Tauri command,
//! generic over [`crate::AppHost`]. The client crates register thin
//! `#[tauri::command]` wrappers (Tauri's `generate_handler!` needs
//! concrete fns in the app crate) that parse nothing and just delegate —
//! the body lives exactly once.
//!
//! Split by responsibility, mirroring the historical per-client layout:
//!
//! - [`block`] — every block mutation (create, edit, todo, indent,
//!   move, collapsed, clipboard). `cut_block` (RFC 0254 phase 4)
//!   renders the block to markdown then moves it to the trash root;
//!   `copy_block_ref` (issue #18) produces its `((blk-XXXXXX))` handle.
//! - [`backlink_edit`] — `edit_backlink_block`, the one mutation aimed
//!   at a page the client is **not** showing. Apart from [`block`]
//!   because every body there may be tolerant of a stale id (the text
//!   stays visible on the open page) and this one must refuse instead.
//! - [`paste`] — the three paste commands: two caret splices and the
//!   view-mode `paste_block_after`, whose anchor is resolved once,
//!   against the open page, before any op.
//! - [`graph`] — `graph_snapshot`, the page graph and the local graph
//!   around a page. The edges are `outl_actions::BacklinkIndex::page_graph`
//!   over the **same** cached index the backlinks panel reads (shared
//!   through `backlink_index_slot::with_backlink_index`), so one build serves
//!   both surfaces. Read-only.
//! - [`page`] — navigate pages and journals, search, refs,
//!   `toggle_pin` (RFC 0254 phase 4: flips the `pinned::` page
//!   property, already op-log-backed), `delete_page`.
//! - [`page_merge`]: `rename_page` and `merge_pages`: the IPC adapter
//!   over `outl_actions::rename_page` / `merge_pages` (RFC 0557), which
//!   re-projects every touched page and retires the stale projection last.
//! - [`page_open`] — the three *open* commands. Split out because they
//!   are a concurrency problem rather than navigation logic: each takes
//!   the workspace mutex that the background reconcile pass holds for
//!   ~314 ms right after `workspace-ready`, and the one the user is
//!   waiting on is today's journal. That module's doc carries the
//!   measurements.
//! - [`peers`] — peer list / status / removal + force-sync (pairing
//!   stays client-side: the two clients return different wire shapes).
//! - [`plugin`] — the run / sync-hooks replies that combine the
//!   [`crate::PluginService`] with a refreshed page view.
//! - [`exec`] — `run_code_block` over `outl_actions::exec`.
//! - [`open_with`] — the OS "Open With → outl" gesture: import an
//!   external `.md` / `.txt` as a page under `open-in/`. The policy is
//!   `outl_actions::open_with`'s; this is the path + lock adapter.
//! - [`history`] — undo / redo of committed block mutations, for any
//!   client whose [`crate::AppHost::history`] returns `Some` (RFC 0254
//!   phase 1: desktop and mobile both do).
//! - [`reminders`] — list / snooze / author `remind::` rules. The
//!   *delivery* of the notification stays per-client (each OS has its
//!   own scheduler); only the "what and when" is shared.
//! - [`link_append`]: the answer to a deep link that proposed a block
//!   (`outl://daily/…?append=…`): status, confirm, cancel. Takes a nonce,
//!   never content; the write is `outl_actions::link_append`'s.
//! - [`journal_stream`]: the continuous journal's spine and its
//!   read-only day previews (never creates, never writes a `.md`).
//! - [`tasks`] and [`journal_days`]: the overview mobile's bottom bar
//!   and week strip read: the open tasks (capped, with the uncapped
//!   total), and which days hold text.
//! - [`telemetry`] — read / write `[telemetry] enabled`, the
//!   crash-reporting opt-out (RFC 0377). Pure config I/O, no workspace
//!   access, and the **only** writer of that flag: the desktop's flat
//!   `Settings` restores the section from disk on save, the way it does
//!   for `[display] backlinks_order` (which is only a default now: the
//!   workspace's synced order wins, see [`view_prefs`]).
//! - [`theme`] — resolve a palette preset. Pure; no workspace access.
//! - [`timeline`] — a page's history, read out of the op log.
//! - [`unlinked_references`]: list the blocks that name a page in plain
//!   text, and turn one mention into a `[[link]]`. The only reader that
//!   asks the shared index for its unlinked half.
//! - [`view_prefs`]: the synced backlinks view (RFC 0683). The section-fold
//!   command and the backlinks filter write loop; the reads and the
//!   storage are `outl_actions::view_prefs`.
//! - [`trash`] — list what was deleted and put one back. Every verdict
//!   is `outl_actions::trash`'s; this is the IPC wrapper and the
//!   landing-page commit (issue #287).
//! - [`trust`] — per-device activity and the plain Markdown export.
//!   Distinct from [`history`]: that is this session's undo stack.
//!   Read-only; there is no restore command.

pub mod asset;
pub mod backlink_edit;
pub mod backlink_filter;
mod backlink_index_slot;
pub mod block;
pub mod block_refs;
pub mod boot;
pub mod exec;
pub mod graph;
pub mod history;
pub mod insert;
pub mod journal_days;
pub mod journal_stream;
pub mod link_append;
pub mod open_with;
pub mod page;
mod page_backlinks;
pub mod page_merge;
pub mod page_open;
pub mod paste;
pub mod peers;
pub mod plugin;
pub mod property;
pub mod reminders;
pub mod shortcuts;
mod subtree_budget;
pub mod tasks;
pub mod telemetry;
pub mod template;
pub mod theme;
pub mod timeline;
pub mod trash;
pub mod trust;
pub mod unlinked_references;
pub mod view_prefs;
