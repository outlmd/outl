//! One entry per shared command, grouped by module.
//!
//! A client invokes a whole `*_commands!` or none of it. There is no
//! "take three of the five" on purpose: that is exactly how `history`
//! ended up desktop-only and `run_auto_run_blocks` / `resolve_embeds`
//! ended up unreachable on the phone — nobody decided, the wrappers were
//! simply never typed. See [`super`] for the full reasoning.
//!
//! A command needing more from Tauri than `State<'_, AppState>` — an
//! `AppHandle`, a second `State` — is not boilerplate and is not here.

/// Asset commands: open an uploaded file, read one as a data URL,
/// import one, attach one to a page.
#[macro_export]
macro_rules! asset_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Open an asset in the OS default application.
            fn open_asset(url: String) -> ::std::result::Result<(), String>
                => $crate::commands::asset::open_asset;

            /// Read an asset's bytes back as a `data:` URL the webview
            /// renders inline (image, PDF).
            async fn read_asset_data_url(url: String) -> ::std::result::Result<String, String>
                => $crate::commands::asset::read_asset_data_url;

            /// Copy a file into the workspace's asset store.
            async fn import_asset_file(source_path: String)
                -> ::std::result::Result<::outl_actions::ImportedAsset, String>
                => $crate::commands::asset::import_asset_file;

            /// Import a file and attach it to `page_id` as a new block.
            fn attach_asset(
                source_path: String,
                page_id: String,
                after_block_id: Option<String>,
            ) -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::asset::attach_asset;
        }
    };
}

/// Block mutations. Every structural and textual edit a GUI client can
/// make to a page.
#[macro_export]
macro_rules! block_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Create a block — see the shared body for the anchor
            /// precedence and its stale-anchor fallback.
            fn create_block(
                page_id: String,
                after_id: Option<String>,
                before_id: Option<String>,
                parent_id: Option<String>,
                text: Option<String>,
            ) -> ::std::result::Result<$crate::state::CreateBlockReply, String>
                => $crate::commands::block::create_block;

            /// Replace a block's text.
            fn edit_block(page_id: String, id: String, text: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::edit_block;

            /// Replace the text of a block cited by a backlink row, on
            /// the page it lives on. Refuses a stale id and a page ahead
            /// of its log instead of re-targeting — see the shared body
            /// for why that is a second command and not a flag.
            fn edit_backlink_block(page_id: String, id: String, text: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::backlink_edit::edit_backlink_block;

            /// Run a structural or task-state mutation on the block a
            /// backlink row shows, on its own page. The `block.rs` twins
            /// of these may re-target a stale id; this one refuses it in
            /// the catalog's own words, for every gesture at once.
            fn backlink_row_op(
                page_id: String,
                id: String,
                op: $crate::commands::backlink_edit::BacklinkRowOp,
            ) -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::backlink_edit::backlink_row_op;

            /// Create an empty block for `o` / `O` on a backlink row, on
            /// its own page: the citing block's first child below a
            /// citing row, the sibling everywhere else. Never
            /// `create_block`, whose append fallback is documented for
            /// the open page only.
            fn create_backlink_sibling(
                page_id: String,
                id: String,
                side: $crate::commands::backlink_edit::BacklinkSide,
                row_depth: u32,
            ) -> ::std::result::Result<$crate::state::CreateBlockReply, String>
                => $crate::commands::backlink_edit::create_backlink_sibling;

            /// Split a block at `char_offset`, returning the new block's id.
            fn split_block(page_id: String, id: String, char_offset: u32)
                -> ::std::result::Result<$crate::state::CreateBlockReply, String>
                => $crate::commands::block::split_block;

            /// Cycle a block's TODO / DOING / DONE marker.
            fn toggle_todo(page_id: String, id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::toggle_todo;

            /// Toggle a block's blockquote prefix.
            fn toggle_quote(page_id: String, id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::toggle_quote;

            /// Move a block to the trash root (invariant 6 — never a
            /// physical removal).
            fn delete_block(page_id: String, id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::delete_block;

            /// Make a block the last child of its previous sibling.
            fn indent_block(page_id: String, id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::indent_block;

            /// Move a block up one level, after its former parent.
            fn outdent_block(page_id: String, id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::outdent_block;

            /// Swap a block with its previous sibling.
            fn move_block_up(page_id: String, id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::move_block_up;

            /// Swap a block with its next sibling.
            fn move_block_down(page_id: String, id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::move_block_down;

            /// Re-parent a block to sit directly after `after_id`.
            fn move_block_after(page_id: String, id: String, after_id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::move_block_after;

            /// Render a block's subtree as markdown, for the clipboard.
            fn copy_block_markdown(id: String)
                -> ::std::result::Result<String, String>
                => $crate::commands::block::copy_block_markdown;

            /// Paste a markdown subtree next to a selected block: under
            /// `parent_id`, else after `after_id`, else at the page end.
            fn paste_block_after(
                page_id: String,
                after_id: Option<String>,
                parent_id: Option<String>,
                text: String,
            ) -> ::std::result::Result<$crate::state::PasteReply, String>
                => $crate::commands::paste::paste_block_after;

            /// Delete a block and return its markdown, so the caller can
            /// hold it in a block clipboard.
            fn cut_block(page_id: String, id: String)
                -> ::std::result::Result<$crate::state::CutBlockReply, String>
                => $crate::commands::block::cut_block;

            /// Fold / unfold a block. The only mutation that deliberately
            /// skips reprojection — see the shared body.
            fn set_block_collapsed(page_id: String, id: String, collapsed: bool)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::set_block_collapsed;

            /// Open every folded ancestor between a block and its page
            /// (a write only for the blocks actually folded).
            fn unfold_ancestors(page_id: String, id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::block::unfold_ancestors;

            /// Paste markdown into a block at `caret`, splitting as needed.
            fn paste_markdown_at(
                page_id: String,
                block_id: String,
                caret: u32,
                text: String,
            ) -> ::std::result::Result<$crate::state::PasteReply, String>
                => $crate::commands::paste::paste_markdown_at;

            /// Paste plain text into a block at `caret`, no outline parsing.
            fn paste_plain_at(
                page_id: String,
                block_id: String,
                caret: u32,
                text: String,
            ) -> ::std::result::Result<$crate::state::PasteReply, String>
                => $crate::commands::paste::paste_plain_at;

            /// Render several blocks' subtrees as one markdown string.
            fn copy_markdown(block_ids: Vec<String>)
                -> ::std::result::Result<String, String>
                => $crate::commands::block::copy_markdown;

            /// The `((block-ref))` handle for a block. Rebuilds the
            /// index from disk, so never synchronous.
            async fn copy_block_ref(id: String)
                -> ::std::result::Result<String, String>
                => $crate::commands::block::copy_block_ref;

            /// The `!((block-embed))` spelling of the same handle —
            /// the GUI's half of the TUI's `/refer-embed`. Same index
            /// build, so async for the same reason.
            async fn copy_block_embed(id: String)
                -> ::std::result::Result<String, String>
                => $crate::commands::block::copy_block_embed;

            /// How many distinct blocks cite each of a page's blocks,
            /// in one batched read of the shared disk index. Zero is
            /// absent from the reply.
            async fn block_ref_counts(ids: Vec<String>)
                -> ::std::result::Result<::std::collections::HashMap<String, u32>, String>
                => $crate::commands::block_refs::block_ref_counts;

            /// The blocks citing one block, as page-backlink rows. Lazy:
            /// only when the user opens the count.
            async fn block_ref_backlinks(id: String)
                -> ::std::result::Result<Vec<::outl_actions::Backlink>, String>
                => $crate::commands::block_refs::block_ref_backlinks;
        }
    };
}

/// The OS "Open With → outl" gesture — import an external `.md` /
/// `.txt` as a page under the `open-in/` namespace.
///
/// Registered by every client even where no OS integration delivers a
/// path yet: an unregistered command costs a feature, an unused one
/// costs a symbol (see [`super`]). Which clients the OS actually hands
/// a file to is recorded as `Capability::OpenExternalFile`.
#[macro_export]
macro_rules! open_with_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Import an external text file and return its page. A file
            /// already imported under this path navigates instead of
            /// importing a second copy.
            async fn open_external_file(source_path: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::open_with::open_external_file;
        }
    };
}

/// Code-block execution (`run`, auto-run on open, embed resolution).
#[macro_export]
macro_rules! exec_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Execute one fenced code block and record its output.
            async fn run_code_block(page_id: String, block_id: String)
                -> ::std::result::Result<$crate::commands::exec::RunCodeBlockReply, String>
                => $crate::commands::exec::run_code_block;

            /// Execute every `auto-run` block on a page.
            async fn run_auto_run_blocks(page_id: String)
                -> ::std::result::Result<$crate::commands::exec::AutoRunReply, String>
                => $crate::commands::exec::run_auto_run_blocks;

            /// Resolve `{{embed}}` handles to their current content.
            async fn resolve_embeds(handles: Vec<String>)
                -> ::std::result::Result<
                    ::std::collections::HashMap<String, $crate::commands::exec::EmbedContent>,
                    String,
                >
                => $crate::commands::exec::resolve_embeds;

            /// Resolve `![[page]]` names to the target page's title and
            /// top-level blocks.
            async fn resolve_page_embeds(names: Vec<String>)
                -> ::std::result::Result<
                    ::std::collections::HashMap<
                        String,
                        $crate::commands::exec::PageEmbedContent,
                    >,
                    String,
                >
                => $crate::commands::exec::resolve_page_embeds;
        }
    };
}

/// Undo / redo of committed block mutations.
#[macro_export]
macro_rules! history_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Revert the last committed mutation on a page. Errors with
            /// `"nothing to undo"` on an empty stack.
            fn undo_page(page_id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::history::undo_page;

            /// Re-apply the mutation the last `undo_page` reverted.
            fn redo_page(page_id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::history::redo_page;
        }
    };
}

/// Page and journal navigation, search, and page-level structure.
///
/// `open_ref` is **not** here: it needs an `AppHandle` to emit its
/// projection-failure event, so each client wires it by hand.
#[macro_export]
macro_rules! page_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Every page in the workspace.
            fn list_all_pages()
                -> ::std::result::Result<::std::vec::Vec<::outl_actions::PageMeta>, String>
                => $crate::commands::page::list_all_pages;

            /// Fuzzy page search for the picker.
            fn search_pages(query: String)
                -> ::std::result::Result<::std::vec::Vec<::outl_actions::PageMeta>, String>
                => $crate::commands::page::search_pages;

            /// Pages carrying `type:: person`, for `@` mentions.
            fn search_persons(query: String)
                -> ::std::result::Result<::std::vec::Vec<::outl_actions::PageMeta>, String>
                => $crate::commands::page::search_persons;

            /// Full-text block search. Rebuilds the index from disk.
            async fn search_blocks(query: String)
                -> ::std::result::Result<::std::vec::Vec<$crate::state::BlockHit>, String>
                => $crate::commands::page::search_blocks;

            /// Emoji autocomplete. Pure — no workspace needed.
            fn outl_emoji_search(query: String, limit: usize)
                -> ::std::result::Result<
                    ::std::vec::Vec<::outl_md::emoji::EmojiHit>,
                    String,
                >
                => plain $crate::commands::page::emoji_search;

            /// Open (creating if absent) today's journal. Async because
            /// it waits on the mutex the background reconcile holds for
            /// ~314 ms right after `workspace-ready`.
            async fn open_today_journal()
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::page_open::open_today_journal;

            /// Open the journal for an ISO date slug.
            async fn open_journal_for(slug: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::page_open::open_journal_for;

            /// Open a page by slug.
            async fn open_page_by_slug(slug: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::page_open::open_page_by_slug;

            /// Open a page or journal only if it still exists; never creates.
            async fn open_existing_page(slug: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::page_open::open_existing_page;

            /// The day before an ISO date slug.
            fn previous_day(slug: String) -> ::std::result::Result<String, String>
                => plain $crate::commands::page::previous_day;

            /// The day after an ISO date slug.
            fn next_day(slug: String) -> ::std::result::Result<String, String>
                => plain $crate::commands::page::next_day;

            /// Today's ISO date slug on this device.
            fn today_slug_cmd() -> String
                => plain $crate::commands::page::today_slug;

            /// Human-readable title for an ISO date slug.
            fn date_title(slug: String) -> ::std::result::Result<String, String>
                => plain $crate::commands::page::date_title;

            /// Resolve a `[[ref]]` target to its page, without opening it.
            fn resolve_ref(target: String)
                -> ::std::result::Result<Option<::outl_actions::PageMeta>, String>
                => $crate::commands::page::resolve_ref;

            /// Toggle a page's `pinned::` property.
            fn toggle_pin(page_id: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::page::toggle_pin;

            /// Move a page to the trash root and drop its projection.
            async fn delete_page(slug: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::page::delete_page;

            /// Backlinks for a page, fetched lazily off the open path.
            async fn page_backlinks(slug: String)
                -> ::std::result::Result<$crate::state::BacklinksReply, String>
                => $crate::commands::page::page_backlinks;

            /// Re-sort backlinks and persist the direction.
            async fn set_backlinks_order(order: String, slug: String)
                -> ::std::result::Result<$crate::state::BacklinksReply, String>
                => $crate::commands::page::set_backlinks_order;

            /// Human labels for a list of node ids (breadcrumbs).
            fn resolve_page_labels(node_ids: Vec<String>)
                -> ::std::result::Result<::std::vec::Vec<String>, String>
                => $crate::commands::page::resolve_page_labels;
        }
    };
}

/// Peer listing and status.
///
/// Pairing (`pair_host` / `pair_join`) and `sync_now` are **not** here:
/// they need an `AppHandle` or the concrete transport, so each client
/// wires them by hand.
#[macro_export]
macro_rules! peer_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Known peers from `peers.json`.
            async fn outl_peer_list()
                -> ::std::result::Result<
                    ::std::vec::Vec<$crate::commands::peers::PeerDto>,
                    String,
                >
                => $crate::commands::peers::peer_list;

            /// Forget a peer.
            async fn outl_peer_remove(id: String) -> ::std::result::Result<bool, String>
                => $crate::commands::peers::peer_remove;

            /// Live reachability for every known peer.
            ///
            /// `with_pending` asks for the `pending_ops` column too, which
            /// is the only part that reads the op log. Reachability is an
            /// in-memory snapshot of the transport's own dials, so a
            /// status poll that leaves it `false` costs nothing. Never
            /// synchronous either way.
            async fn outl_peer_status(with_pending: bool)
                -> ::std::result::Result<
                    ::std::vec::Vec<$crate::commands::peers::PeerStatusDto>,
                    String,
                >
                => $crate::commands::peers::peer_status;
        }
    };
}

/// The property catalogue that feeds key autocomplete.
#[macro_export]
macro_rules! property_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Property keys used anywhere in the workspace, most-used
            /// first.
            fn known_property_keys()
                -> ::std::result::Result<
                    ::std::vec::Vec<$crate::commands::property::PropertyKey>,
                    String,
                >
                => $crate::commands::property::known_property_keys;
        }
    };
}

/// The `(chord, action)` catalog and the per-client support matrix
/// (root `CLAUDE.md` invariant 12).
///
/// Every entry is `plain` (the catalog is static), so `$state` is
/// never expanded — it is kept so a client invokes all twelve modules
/// the same way, and so adding a stateful command here needs no call-site
/// change.
#[macro_export]
macro_rules! shortcut_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Every default binding shipped by `outl-shortcuts`.
            fn list_shortcut_bindings() -> ::std::vec::Vec<::outl_shortcuts::Binding>
                => plain $crate::commands::shortcuts::list_shortcut_bindings;

            /// What every client does with every action in the catalog.
            fn list_action_support()
                -> ::std::vec::Vec<$crate::commands::shortcuts::ActionSupportDto>
                => plain $crate::commands::shortcuts::list_action_support;
        }
    };
}

/// Structural templates.
#[macro_export]
macro_rules! template_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Every structural template in the workspace, for the
            /// `/template` picker.
            ///
            /// The `_cmd` suffix avoids a glob-import collision with the
            /// `outl_actions::list_templates` action.
            fn list_templates_cmd()
                -> ::std::result::Result<
                    ::std::vec::Vec<$crate::state::TemplateDto>,
                    String,
                >
                => $crate::commands::template::list_templates;

            /// Deep-copy a template under `target_block`.
            fn instantiate_template_at(name: String, target_block: String)
                -> ::std::result::Result<$crate::state::PageView, String>
                => $crate::commands::template::instantiate_template_at;
        }
    };
}

/// Theme lookup. Pure — no workspace, no host.
///
/// Every entry is `plain` (config + presets, no workspace), so `$state`
/// is never expanded — kept for call-site uniformity across the twelve
/// modules.
#[macro_export]
macro_rules! theme_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Names of every built-in preset.
            fn list_themes() -> ::std::vec::Vec<String>
                => plain $crate::commands::theme::list_themes;

            /// A preset's palette, or the configured one when `name` is
            /// `None`.
            fn get_theme(name: Option<String>) -> ::outl_theme::Palette
                => plain $crate::commands::theme::get_theme;

            /// The `[theme]` config block (preset + light/dark pair).
            fn get_theme_config() -> $crate::commands::theme::ThemeConfigDto
                => plain $crate::commands::theme::get_theme_config;
        }
    };
}

/// A page's history out of the op log. Read-only, and distinct from
/// [`history_commands`], which is this session's undo stack.
#[macro_export]
macro_rules! timeline_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Every change to a page, newest first, read from the op log.
            async fn page_timeline(page_id: String, limit: Option<usize>)
                -> ::std::result::Result<
                    $crate::commands::timeline::PageTimelineDto,
                    String,
                >
                => $crate::commands::timeline::page_timeline;

            /// What the op log holds from each device (sync panel).
            async fn device_activity()
                -> ::std::result::Result<$crate::commands::trust::DeviceActivityDto, String>
                => $crate::commands::trust::device_activity;

            /// Copy every page and asset into a new folder (default: next to the workspace).
            async fn export_markdown(dest_dir: Option<String>)
                -> ::std::result::Result<$crate::commands::trust::ExportReportDto, String>
                => $crate::commands::trust::export_markdown;
        }
    };
}

/// The overview mobile's bottom bar and week strip read: the open
/// tasks (capped, with the uncapped total) and which days hold text.
#[macro_export]
macro_rules! overview_commands {
    ($state:ty) => {
        $crate::tauri_commands! {
            state = $state;

            /// Open tasks (`TODO` / `DOING`) across every page.
            async fn list_open_tasks()
                -> ::std::result::Result<$crate::commands::tasks::OpenTasks, String>
                => $crate::commands::tasks::list_open_tasks;

            /// Journal days in `from..=to` with at least one non-empty block.
            async fn journal_days_with_content(from: String, to: String)
                -> ::std::result::Result<::std::vec::Vec<String>, String>
                => $crate::commands::journal_days::journal_days_with_content;
        }
    };
}
