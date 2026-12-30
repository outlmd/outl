//! Plain state types for the TUI — no behaviour, no rendering.
//!
//! Everything in here is a data definition: the `App` struct, mode and
//! overlay enums, history snapshots, the autocomplete and search
//! payloads. The actions that mutate them live in [`crate::actions`];
//! the key handlers that decide *when* to call them live in
//! [`crate::input`]; the rendering lives in [`crate::view`].
//!
//! Visibility is `pub(crate)` because every other module in this crate
//! reads or writes these types, but nothing outside `outl-tui` should.

pub(crate) use crate::actions::nav::search::LastSearch;
use crate::edit_buffer::EditBuffer;
use crate::pending_page_action::PendingPageAction;
use crate::theme::Theme;
use chrono::NaiveDate;
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_md::index::WorkspaceIndex;
use outl_md::parse::{OutlineNode, ParsedPage};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

pub(crate) const HELP_HINT_NORMAL: &str =
    "i edit  o new  c fold  Enter open ref  K/J move  C-T TODO  u undo  ? help  q q";
pub(crate) const HELP_HINT_SIDEBAR: &str =
    "j/k move  Tab section  Enter open  d delete  Esc outline  ? help  q q";
pub(crate) const HELP_HINT_BACKLINK: &str = "j/k move  i edit cite  Esc outline  ? help  q q";
pub(crate) const HELP_HINT_INSERT: &str =
    "Esc commit  Enter new block  Ctrl+T TODO  Tab indent  Shift-Tab outdent  Alt+↑/↓ move";
pub(crate) const HELP_HINT_VISUAL: &str =
    "j/k extend  d/x delete  y yank  Tab indent  S-Tab outdent  Esc cancel";

/// Footer hint for the current mode and keyboard focus.
pub(crate) fn footer_help_hint(app: &App) -> &'static str {
    match &app.mode {
        Mode::Insert { .. } => HELP_HINT_INSERT,
        Mode::Visual { .. } => HELP_HINT_VISUAL,
        Mode::Normal => {
            if app.sidebar_focus.is_some() {
                HELP_HINT_SIDEBAR
            } else {
                match app.focus {
                    Focus::Backlink { .. } => HELP_HINT_BACKLINK,
                    Focus::Outline | Focus::Unlinked { .. } => HELP_HINT_NORMAL,
                }
            }
        }
    }
}

/// Maximum entries in either history stack. Past this, oldest entries
/// drop off the front. Enough for many minutes of fluent editing without
/// becoming a memory issue.
pub(crate) const MAX_HISTORY: usize = 200;

/// Where Insert-mode edits get committed.
///
/// `CurrentPage` is the historical path: mutate `App.page` and save
/// through `current_path()`. `SourcePage` is the cross-page route used
/// when the user edits a backlink in place — the buffer commits as an
/// op on the citing block, keyed by id, leaving `App.view` alone.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EditTarget {
    CurrentPage,
    SourcePage {
        /// Root of the page the citing block lives on.
        page: NodeId,
        /// The citing block itself, which is the whole cursor here —
        /// see `actions::block::backlink_target`.
        block: NodeId,
    },
}

/// Insert vs Normal vs Visual.
///
/// Visual is a Normal sibling that adds a range anchor: every block
/// between `anchor` and the current selection is considered selected
/// for batch operations (delete, indent, outdent).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Mode {
    Normal,
    /// Editing the block at `block_path`, interpreted against
    /// `App.page`. A `SourcePage` target carries the block's id
    /// instead, so `block_path` is unused on that route.
    Insert {
        target: EditTarget,
        block_path: Vec<usize>,
        buffer: EditBuffer,
        original_text: String,
    },
    /// Multi-block selection anchored at `anchor` (flat index). The
    /// other end of the range is `App::selected`.
    Visual {
        anchor: usize,
    },
}

/// Which view is current.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum View {
    Journal(NaiveDate),
    Page(PathBuf),
}

/// Visual severity of a toast notification. Drives the icon and the
/// color the renderer applies — semantic, not free-form, so a
/// production-mode bug ("status was overwritten before the user could
/// read it") shows up consistently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToastKind {
    Success,
    Info,
    Warning,
    Error,
}

/// One stacked notification rendered in the bottom-right corner.
///
/// Toasts are *additive*: pushing a new one doesn't clobber the
/// previous one's text the way `status` does. The renderer stacks
/// them above the footer until each one's `until` instant has
/// passed, then the event loop sweeps the expired ones out.
#[derive(Debug, Clone)]
pub(crate) struct Toast {
    pub(crate) message: String,
    pub(crate) kind: ToastKind,
    pub(crate) until: std::time::Instant,
}

/// Which section of the sidebar the user is browsing when focus is on
/// the sidebar. The three sections are stacked vertically; Tab cycles
/// forward, Shift-Tab backward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SidebarSection {
    Calendar,
    Pinned,
    Recent,
}

/// Where the cursor lives — inside the current page's outline (default)
/// or inside the inline backlinks section below it.
///
/// We carry focus as a *peer of `Mode`* rather than rewriting
/// `selected: usize` because the vast majority of action methods
/// (delete, indent, yank, visual range, undo snapshots) operate on the
/// current page only. Splitting `selected` into a Selection enum would
/// touch ~40 call sites for a feature that's really a different mode
/// with a different commit target.
///
/// `Focus::Backlink { idx, node }`: `idx` indexes
/// `app.backlinks_for_current()`; `node` is a descendant of that row's
/// citing block (`None` = the block itself), read from
/// [`App::backlink_subtree`] and held as an id, since paths go stale on
/// refetch. A stale `idx` or missing `node` falls back, never panics.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Focus {
    #[default]
    Outline,
    Backlink {
        idx: usize,
        node: Option<outl_core::id::NodeId>,
    },
    /// A row of the open Unlinked references section.
    Unlinked { idx: usize },
}

/// An armed Normal-mode op waiting for a follow-up character. Armed
/// by `r`, `f`, `F`; consumed by the next `Char(_)` keystroke. The
/// follow-up resolution lives in `input::normal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PendingInputOp {
    /// `r{ch}` — replace the char under the cursor with `ch`.
    ReplaceChar,
    /// `f{ch}` — find next `ch` on the current block, forward.
    FindCharForward,
    /// `F{ch}` — find previous `ch`, backward.
    FindCharBackward,
}

/// One reversible step.
#[derive(Debug, Clone)]
pub(crate) struct HistorySnapshot {
    pub(crate) page: ParsedPage,
    pub(crate) selected: usize,
    pub(crate) cursor_col: usize,
    pub(crate) view_path: PathBuf,
}

/// Modal overlays shown above the main panes.
///
/// Mutually exclusive — only one at a time. Each one captures the key
/// stream while it's open; Esc closes any of them.
#[derive(Debug)]
pub(crate) enum Overlay {
    /// Fuzzy-search popup for opening pages and journals by title.
    QuickSwitch(QuickSwitchState),
    /// Workspace-wide search across all blocks.
    Search(SearchState),
    /// Vim-style command line (`:open`, `:theme`, `:q`...).
    Command(CommandState),
    /// Error / warning shown to the user. Modal — any key dismisses.
    /// For failures too long for the status line (compile errors,
    /// traps, multi-line stderr).
    Error(ErrorState),
    /// Notion-style slash command menu: every command is listed with a
    /// description, which the `:` (vim command palette) line never does.
    Slash(SlashState),
    /// Template picker: fuzzy-searchable list of template pages.
    TemplatePicker(TemplatePickerState),
    /// Plugin settings: edit config + secret fields of installed plugins.
    PluginSettings(PluginSettingsState),
    /// Reminders: every block carrying a `remind::`, grouped by next
    /// fire. Snooze / done; `actions/reminders.rs` owns delivery.
    Reminders(RemindersState),
    /// Property editor for the selected block (or for the page): the
    /// discoverable counterpart to `:prop` / `:prop-page`.
    Properties(PropertiesState),
    /// Per-device pending and the merged edits log, with undo (`:sync`).
    SyncPanel(crate::actions::sync_panel::SyncPanelState),
    /// What you have deleted, and the way back (`/trash`).
    Trash(crate::actions::trash::TrashState),
    /// The blocks that cite the selected block (`g b`).
    BlockRefs(crate::actions::block_refs::BlockRefsState),
    /// The `/date` month grid over a live Insert buffer.
    DatePicker(crate::actions::date_picker::DatePickerState),
    /// The find-in-page bar (`Ctrl+F`, `/find-in-page`).
    Find(crate::actions::find::FindState),
}

/// Which set of properties [`Overlay::Properties`] is editing.
///
/// One overlay, two scopes, because the two are the same editor over
/// two `Vec<(String, String)>` — `p` toggles between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PropertyScope {
    /// `key:: value` lines under the selected block.
    Block,
    /// The `.md`'s top-of-file properties (`icon::`, `type::`, ...).
    Page,
}

impl PropertyScope {
    pub(crate) fn label(self) -> &'static str {
        match self {
            PropertyScope::Block => "block",
            PropertyScope::Page => "page",
        }
    }
}

/// Which half of an in-flight property the keystrokes go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PropertyField {
    Key,
    Value,
}

/// One property being typed inside the properties overlay.
///
/// Two buffers rather than a form: the TUI is modal, so `Enter`
/// advances Key → Value → commit and `Esc` aborts the whole thing.
/// Tabbing between fields is what a form would do, and it fights vim.
#[derive(Debug)]
pub(crate) struct PropertyEdit {
    /// Where the caret is.
    pub(crate) field: PropertyField,
    pub(crate) key: String,
    pub(crate) value: String,
    /// `Some(key)` when editing an existing row — the key is fixed
    /// there and only the value is editable. `None` while creating.
    pub(crate) original_key: Option<String>,
    /// Catalogue entries matching the typed key prefix, most-used
    /// first. Recomputed on every keystroke in the Key field.
    pub(crate) key_matches: Vec<String>,
    /// Index the next `Tab` will apply, so repeated `Tab` cycles.
    pub(crate) key_match_idx: usize,
}

/// State of the properties overlay.
///
/// `rows` is a snapshot of the parsed AST taken whenever the overlay
/// opens or a write lands — the same place `:prop` reads and writes.
/// Asking the op log instead would show properties the user cannot
/// see on screen yet (a write only reaches the tree at the next save
/// boundary), which is the mismatch `actions/reminders.rs` documents.
#[derive(Debug)]
pub(crate) struct PropertiesState {
    pub(crate) scope: PropertyScope,
    /// `(key, value)` pairs currently on the target, in file order.
    pub(crate) rows: Vec<(String, String)>,
    /// Cursor into `rows`.
    pub(crate) selected: usize,
    /// The in-flight edit; `None` while navigating.
    pub(crate) editing: Option<PropertyEdit>,
    /// First `d` of the `dd` chord landed, waiting for the second.
    pub(crate) pending_delete: bool,
    /// Transient status / refusal line at the bottom of the overlay.
    pub(crate) message: Option<String>,
    /// Property keys already used anywhere in the workspace, most-used
    /// first. Snapshotted on open: the catalogue is a scan of the
    /// property map, and re-running it per keystroke buys nothing —
    /// no key can appear while the overlay owns the keyboard.
    pub(crate) known_keys: Vec<String>,
}

/// State of the reminders overlay: the scanned list plus a cursor.
///
/// The list is a snapshot taken when the overlay opens — a reminder is
/// a wall-clock thing and re-scanning per keystroke would walk every
/// page's `.md` for nothing.
#[derive(Debug)]
pub(crate) struct RemindersState {
    /// Every reminder in the workspace, soonest first.
    pub(crate) all: Vec<outl_actions::reminders::Reminder>,
    /// Index into `all` of the highlighted row.
    pub(crate) selected: usize,
}

#[path = "state_plugin_settings.rs"]
mod plugin_settings;
pub(crate) use plugin_settings::{PluginSettingsEntry, PluginSettingsState};

/// One entry in the slash menu.
///
/// Built-in commands carry names from the
/// [`crate::commands::CommandRegistry`]; plugin-contributed commands
/// carry owned strings plus a [`SlashOrigin::Plugin`] tag so
/// `accept_slash` routes them to the `PluginHost` instead of the
/// registry. Both kinds share this one filterable list.
#[derive(Debug, Clone)]
pub(crate) struct SlashCommand {
    /// Name as typed / displayed: `prop`, `search`, `run`, or a
    /// plugin command's title.
    pub(crate) name: String,
    /// One-liner shown next to the name.
    pub(crate) description: String,
    /// When true, accepting opens the vim command palette pre-filled
    /// with `<name> ` so the user can supply arguments
    /// (`prop priority high`). When false the command runs immediately.
    /// Always false for plugin commands (no arg surface in d0).
    pub(crate) needs_args: bool,
    /// Where this command runs when accepted.
    pub(crate) origin: SlashOrigin,
}

/// Dispatch target for an accepted slash command.
#[derive(Debug, Clone)]
pub(crate) enum SlashOrigin {
    /// A shipped command in the [`crate::commands::CommandRegistry`],
    /// dispatched by `name`.
    Builtin,
    /// A plugin-contributed command, dispatched to the `PluginHost` by
    /// `(plugin_id, command_id)`.
    Plugin {
        plugin_id: String,
        command_id: String,
    },
}

/// State of the template picker overlay.
#[derive(Debug)]
pub(crate) struct TemplatePickerState {
    pub(crate) query: EditBuffer,
    /// All templates in the workspace, fetched once on open.
    pub(crate) all: Vec<outl_actions::TemplateEntry>,
    /// Indices into `all` matching the current query.
    pub(crate) filtered: Vec<usize>,
    /// Index into `filtered` of the highlighted entry.
    pub(crate) selected: usize,
}

/// State of the slash overlay.
#[derive(Debug)]
pub(crate) struct SlashState {
    pub(crate) query: EditBuffer,
    /// Available commands. Filtered by fuzzy match against `query`.
    pub(crate) candidates: Vec<SlashCommand>,
    /// Index of the highlighted candidate.
    pub(crate) selected: usize,
}

/// Payload for [`Overlay::Error`].
#[derive(Debug)]
pub(crate) struct ErrorState {
    /// Short header — e.g. "rust failed to compile".
    pub(crate) title: String,
    /// Full body. Multi-line OK; the renderer wraps and scrolls.
    pub(crate) body: String,
}

/// One entry in the quick switcher result list.
#[derive(Debug, Clone)]
pub(crate) struct SwitchCandidate {
    /// Display label (title for pages, ISO date for journals).
    pub(crate) label: String,
    /// Slug or date, used to derive the filename on open.
    pub(crate) key: String,
    pub(crate) aliases: Vec<String>, // matched like the title; empty for journals
    pub(crate) kind: SwitchKind,     // where to open it
    pub(crate) score: i32,           // last fuzzy score, for sort stability
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SwitchKind {
    Page,
    Journal,
}

#[derive(Debug)]
pub(crate) struct QuickSwitchState {
    pub(crate) query: EditBuffer,
    /// The full candidate set captured when the switcher opens.
    /// Treated as read-only after `open_quick_switch` populates it:
    /// `refresh_quick_switch` always filters *from here* into
    /// `candidates` and never writes back, so deleting query
    /// characters can always restore candidates a longer query had
    /// dropped.
    pub(crate) all_candidates: Vec<SwitchCandidate>,
    /// The filtered + scored subset currently shown, recomputed from
    /// `all_candidates` on every keystroke.
    pub(crate) candidates: Vec<SwitchCandidate>,
    pub(crate) selected: usize,
    /// One-slot cache for the preview pane so the renderer doesn't
    /// re-read the highlighted page from disk on every frame. Keyed
    /// by the candidate's `key` (slug or ISO date); the renderer
    /// invalidates whenever the cached key doesn't match the
    /// currently selected candidate. `RefCell` because the
    /// `render_app` path holds `QuickSwitchState` by shared
    /// reference — interior mutability lets us refresh the slot
    /// without rippling `&mut` through every view function.
    pub(crate) preview_cache: std::cell::RefCell<Option<(String, String)>>,
}

/// One search hit — a single block matching the query.
#[derive(Debug, Clone)]
pub(crate) struct SearchHit {
    /// Display label (page title or journal date).
    pub(crate) page_label: String,
    /// `icon::` of the source page, if set — rendered before the
    /// label in the search overlay.
    pub(crate) page_icon: Option<String>,
    /// Which file the hit lives in.
    pub(crate) md_path: PathBuf,
    /// Snippet around the match.
    pub(crate) snippet: String,
    /// DFS path to the block, resolved after the page loads (#449).
    pub(crate) block_path: Vec<usize>,
    /// Fuzzy score for ranking.
    pub(crate) score: i32,
}

#[derive(Debug)]
pub(crate) struct SearchState {
    pub(crate) query: EditBuffer,
    pub(crate) hits: Vec<SearchHit>,
    pub(crate) selected: usize,
}

#[derive(Debug)]
pub(crate) struct CommandState {
    /// Current command buffer (without the leading `:`).
    pub(crate) buffer: EditBuffer,
}

/// Inline autocomplete trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AutocompleteKind {
    /// User typed `[[`; pick a page title.
    PageRef,
    /// User typed `#`; pick a tag (any existing page name).
    Tag,
    /// User typed `((`; pick a block by its text. Candidates are
    /// **handles** (`blk-XXXXXX`); the popup looks each handle's
    /// `BlockEntry.text` up in the index for display.
    BlockRef,
    /// User typed `/` at the start of a word; pick a slash command.
    /// On accept, the trigger + query are removed from the buffer
    /// and the command runs (or pops the `:` palette for arg entry).
    SlashCommand,
    /// User typed `@` at the start of a word; pick a **person**.
    /// Candidates are page titles where `type:: person` is set
    /// (filtered through `WorkspaceIndex::pages_by_type`).
    /// On accept the trigger + query are replaced with
    /// `[[@<title>]]` — a regular wikilink whose target carries the
    /// `@` prefix as a visual mention affordance.
    /// Unlike `Tag`, the query **allows spaces** so composite names
    /// like `@Thiago Avelino` work.
    Mention,
    /// User typed `:` at the start of a word or after whitespace,
    /// followed by `[a-z]`. Candidates are shortcodes ranked by
    /// `outl_md::emoji::search`; the popup row shows the glyph on the
    /// left and `:shortcode:` on the right. On accept the trigger +
    /// query are replaced with the canonical `:shortcode:` form (the
    /// `.md` always stores the shortcode literal, never the glyph —
    /// see `docs/markdown-format.md` § "Emoji shortcodes").
    Emoji,
}

#[derive(Debug)]
pub(crate) struct AutocompleteState {
    pub(crate) kind: AutocompleteKind,
    /// Chars typed after the trigger (the query so far).
    pub(crate) query: String,
    /// Filtered candidates (page entries).
    pub(crate) candidates: Vec<String>,
    /// Highlighted index in `candidates`.
    pub(crate) selected: usize,
}

pub(crate) struct App {
    pub(crate) icons: crate::icons::IconSet,
    pub(crate) workspace_root: PathBuf,
    pub(crate) workspace: Workspace,
    pub(crate) hlc: HlcGenerator,
    pub(crate) orphans_log: PathBuf,

    pub(crate) view: View,
    /// In-memory AST for the current view. The "truth" for what's drawn.
    pub(crate) page: ParsedPage,
    /// Flat index of the currently selected block in the outline (DFS preorder).
    pub(crate) selected: usize,
    /// Number of blocks (cached for selection bounds).
    pub(crate) flat_len: usize,
    /// Char-index cursor within the selected block in Normal mode.
    /// Lets users navigate inside a line and trigger "open under cursor"
    /// on a `[[ref]]`, `#tag`, or `[[YYYY-MM-DD]]`. Resets to 0 whenever
    /// the selected block changes.
    pub(crate) cursor_col: usize,

    /// All pages on disk. Used by the quick switcher (`Ctrl+P`) and
    /// `collect_switch_candidates` — the sidebar that used to render
    /// this list was removed; the data is still tracked for navigation.
    pub(crate) page_list: Vec<PathBuf>,

    pub(crate) mode: Mode,
    pub(crate) show_help: bool,
    /// Selected help tab when `show_help` is true. `h/l` cycle
    /// horizontally between sections (Normal / Insert / Visual /
    /// Overlays / Dates) — splits the wall-of-text help into
    /// glance-able panes.
    pub(crate) help_tab: usize,
    /// Vertical scroll offset inside the active help tab. `j/k` and
    /// `↓/↑/PgUp/PgDn/g/G` drive this while the popup is open.
    /// Resets to 0 whenever the user switches tabs so the new tab's
    /// content starts from the top, not at a stale offset.
    pub(crate) help_scroll: u16,
    pub(crate) pending_chord: Option<char>,
    /// Armed Normal-mode op waiting for the next keystroke. `r`, `f`,
    /// `F` arm this; the next `Char(c)` consumes it and applies the
    /// corresponding action. Mutually exclusive with `pending_chord`
    /// — both are armed by a single keystroke and the next key
    /// resolves exactly one of them.
    pub(crate) pending_input_op: Option<PendingInputOp>,
    /// First chord of a two-chord **plugin** keybinding, buffered while
    /// we wait on the second keypress. Separate from `pending_chord`
    /// (which is the native vim chord accumulator) so plugin sequences
    /// like `Ctrl+T A` never interfere with — and are never shadowed
    /// by — the built-in `d`/`g`/`y`/`z` chords. Only ever set when the
    /// first chord is a strict prefix of some registered plugin binding
    /// and matches no native action; see `input/normal.rs`.
    pub(crate) pending_plugin_chord: Option<outl_shortcuts::Chord>,
    pub(crate) status: String,

    /// Last Visual range, captured every time the user leaves Visual
    /// mode. vim's `gv` re-enters Visual with this range. `None` means
    /// no Visual session has happened yet in this app instance.
    pub(crate) last_visual: Option<(usize, usize)>,

    /// Non-fatal parser recoveries for the currently-loaded `.md`.
    ///
    /// Populated by [`App::load_current_no_autorun`] from
    /// `ParsedPage.warnings`. Drives the inline banner above the
    /// outline + the chip in the status line so the user knows
    /// outl had to recover lines from a file that doesn't fully
    /// match the dialect (typical case: leading `# heading`,
    /// free paragraph, imported markdown).
    ///
    /// The view is **non-destructive**: blocks built from a
    /// recovered line render normally; the next save normalises
    /// the file to `- <raw>`. Nothing is deleted on the user's
    /// behalf — they decide when to clean up.
    pub(crate) parse_warnings: Vec<outl_md::ParseWarning>,

    /// Why the current page has stopped syncing, when it has — and the
    /// words it is told in, from `outl_actions::refusal`.
    ///
    /// Written by every [`App::load_current_no_autorun`], so a load whose
    /// re-projection succeeds clears it. Rendered persistently, and why
    /// that matters: `view/ahead_of_log_banner.rs`.
    pub(crate) md_ahead_of_log: Option<outl_actions::refusal::AheadOfLogNotice>,

    /// The current page's `.md` exists on disk but could not be read
    /// (permissions, a raw `EIO`, an iCloud placeholder whose bytes
    /// haven't downloaded yet, invalid UTF-8).
    ///
    /// **A read failure must never become a write.** `parse("")` yields
    /// an empty AST, and the ordinary commit path would happily render
    /// that emptiness back over a page full of the user's work — then
    /// reconcile it, sending every block to the trash on every device.
    /// So the load path leaves this set, [`App::persist`] refuses to
    /// write while it is, and the flag clears on the next successful
    /// load of that page.
    pub(crate) load_failed: bool,

    /// Modal overlay (quick switcher, search, command palette). `None`
    /// in regular Normal/Insert mode.
    pub(crate) overlay: Option<Overlay>,

    /// Insert-mode inline autocomplete (`[[`, `#`, `/`…); cleared before any overlay opens from Insert.
    pub(crate) autocomplete: Option<AutocompleteState>,

    /// Persisted last-search results so `n`/`N` can navigate hits
    /// after the search overlay is closed.
    pub(crate) last_search: Option<LastSearch>,

    /// Yank register — one or more blocks copied via `yy` (Normal) or
    /// `y` (Visual). `p` / `P` paste these.
    pub(crate) yank_register: Vec<OutlineNode>,

    /// Last `((blk-XXXXXX))` token yanked via the `yr` chord. Lets the
    /// user pick a block ref handle without leaving the keyboard:
    /// `yr` to capture, then type / paste manually somewhere else.
    /// `None` means the chord was never invoked in this session.
    pub(crate) last_yanked_ref: Option<String>,

    /// Derived index of pages, titles and backlinks. Used by the
    /// backlinks panel, quick switcher, autocomplete, icon decoration.
    ///
    /// Built off the critical path: `App::new` starts with an empty
    /// index and spawns a background thread that scans the whole
    /// workspace. The thread's result lands here via
    /// [`App::poll_index_updates`] — TUI is interactive in the
    /// meantime, just without backlinks/icons until the build finishes.
    pub(crate) index: WorkspaceIndex,

    /// In-flight workspace-index build, if any. Set by
    /// [`App::spawn_index_rebuild`], drained by
    /// [`App::poll_index_updates`]. `None` when the index is up to
    /// date.
    pub(crate) index_rx: Option<std::sync::mpsc::Receiver<WorkspaceIndex>>,

    /// Pre-computed backlinks index over the whole workspace.
    ///
    /// Built **on a worker thread** from the `.md` files on disk
    /// (`build_backlink_index_from_disk`), never from the workspace tree:
    /// reading every block via `Workspace::block_text` would materialize a
    /// lazy-boot vault (#179), and reading 2800+ `.md` inline on the event
    /// loop froze the open. `None` until the first build lands (the panel
    /// / footer count just show nothing until then). A local edit patches
    /// the current page in place ([`App::reindex_backlinks_for_slug`],
    /// `O(one page)`); a whole-workspace change (reload, plugin, delete)
    /// re-spawns the background build.
    ///
    /// Still a `RefCell` so the read-only render path reads it via
    /// `&self`; the worker's result is swapped in from
    /// [`App::poll_backlink_index_updates`].
    pub(crate) backlink_index: std::cell::RefCell<Option<outl_actions::BacklinkIndex>>,
    /// Nested-pages rows, memoised by slug; every workspace change drops
    /// them via `App::invalidate_namespace_children`. The derivation is
    /// two full-workspace scans: see `App::namespace_children_for_current`.
    pub(crate) namespace_children:
        std::cell::RefCell<Option<(String, Vec<outl_actions::NamespaceChild>)>>,
    /// The backlinks panel's memoised lines; see `view::backlinks::memo`.
    pub(crate) panel_memo: crate::view::backlinks::PanelMemo,
    /// Open state and memos of the Unlinked references section.
    pub(crate) unlinked: crate::actions::nav::unlinked::UnlinkedSection,
    /// Receiver for an in-flight background backlink-index build (see
    /// [`App::spawn_backlink_index_rebuild`]). `Some` while a worker is
    /// running; drained by [`App::poll_backlink_index_updates`].
    pub(crate) backlink_index_rx: Option<std::sync::mpsc::Receiver<outl_actions::BacklinkIndex>>,

    /// `true` when this workspace is using the JSONL backend (shared
    /// across devices via iCloud / Syncthing / etc.). Set at boot
    /// from `[workspace].storage`; controls whether the peer-ops
    /// poller actually fires. A SQLite workspace that happens to
    /// have an `ops/` directory on disk (manual mkdir, leftover
    /// from a partial migration) must NOT be polled — opening
    /// `JsonlStorage` against it would replace the materialised
    /// workspace with an empty one and the user would see every
    /// block disappear.
    pub(crate) shared_workspace: bool,

    /// Receives a `()` notification whenever a peer (mobile, another
    /// TUI) writes new ops into `<root>/ops/`. Drained by
    /// [`App::poll_jsonl_updates`], which reopens the workspace and
    /// refreshes the in-memory `ParsedPage`.
    ///
    /// `None` for workspaces that use the SQLite backend (no shared
    /// op log to watch).
    pub(crate) jsonl_rx: Option<std::sync::mpsc::Receiver<()>>,

    /// Active sync transport, if one is wired in. `None` means the
    /// default filesystem/iCloud behaviour: `spawn_jsonl_poller`
    /// falls back to `outl_actions::FileSyncTransport` (poll `ops/`
    /// every 2 s). `Some(_)` (e.g. `IrohSyncTransport`) takes over
    /// both change detection (`start`) and the post-commit announce
    /// hook (`announce_local_ops`). Behind an `Arc` so the poller
    /// thread can hold its own handle.
    pub(crate) sync_transport: Option<std::sync::Arc<dyn outl_actions::SyncTransport>>,

    /// Set by [`App::poll_jsonl_updates`] when the poller fires while
    /// the user is in [`Mode::Insert`]. We can't safely reopen the
    /// workspace mid-edit (the in-flight `ParsedPage` would be lost),
    /// so we remember that a peer wrote ops and apply the reload
    /// during the next `commit_insert` once the buffer is flushed.
    pub(crate) pending_reload: bool,

    /// Receives the list of `.md` files the background scanner
    /// flagged as out-of-sync with the op log — either no sidecar
    /// (just imported / dropped in by vim) or `last_synced_hash`
    /// doesn't match.
    ///
    /// Drained by [`App::poll_orphan_md_updates`] which runs
    /// `reconcile_md` on the main thread, creating the missing
    /// ops + sidecar so future renders see the file properly.
    pub(crate) orphan_md_rx: Option<std::sync::mpsc::Receiver<Vec<std::path::PathBuf>>>,

    /// Whether to draw the inline backlinks section below the outline.
    /// Toggled with `B`. Default `true` so users discover the feature.
    pub(crate) show_backlinks: bool,

    /// Direction of the inline backlinks list (issue #142): `true` is newest
    /// first. The workspace's value (RFC 0683, `Ctrl+O` writes it), else
    /// `backlinks_order_default`.
    pub(crate) backlinks_newest_first: bool,
    /// `[display] backlinks_order` captured at boot, for a workspace with none.
    pub(crate) backlinks_order_default: outl_config::BacklinksOrder,

    /// Which day the sidebar calendar grid starts on (issue #94).
    /// Loaded from `[calendar] week_start` at boot; a pure display
    /// preference, never an Op. The desktop and mobile mini-calendars
    /// read the same field over the Tauri bridge.
    pub(crate) calendar_week_start: outl_config::WeekStart,

    /// Left sidebar visible (`\`). Off by default; session only.
    pub(crate) show_sidebar: bool,
    /// Focus mode (`z f`): outline only, no header or status bar.
    pub(crate) focus_mode: bool,

    /// Sidebar focus state. Tracks which section the user is browsing
    /// when the sidebar has focus (vs. the outline). `None` means the
    /// outline owns the keyboard; `Some(_)` means the next `j/k/Enter`
    /// goes to the sidebar list.
    pub(crate) sidebar_focus: Option<SidebarSection>,

    /// Sidebar cursor inside the currently focused section (0-based).
    /// Only meaningful when `sidebar_focus.is_some()`.
    pub(crate) sidebar_cursor: usize,

    /// A page action awaiting its `y`: the page delete (sidebar `d`,
    /// the `g d` chord), `/merge <page>`, or the name collision
    /// `/rename <new name>` ran into. The next keystroke resolves it:
    /// `y` / `Y` confirms, any other key cancels (and is swallowed,
    /// matching the `pending_input_op` contract). The status line
    /// renders the prompt while this is `Some`.
    ///
    /// One slot for all three on purpose — see
    /// [`crate::pending_page_action`].
    pub(crate) pending_page_action: Option<PendingPageAction>,

    /// LRU of recently-opened paths. Newest first; bounded to a small
    /// window so the sidebar's `Recent` section stays scannable.
    /// In-memory only for now — persisting to `.outl/state.toml` is a
    /// planned stretch.
    pub(crate) recent_paths: Vec<PathBuf>,

    /// Stack of transient notifications shown in the bottom-right
    /// corner. Each one carries its own expiry; the event loop sweeps
    /// the expired ones out so they don't accumulate. Independent
    /// from `status`, which still drives the single-line footer
    /// message (e.g. chord prompts).
    pub(crate) toasts: Vec<Toast>,
    /// When the reminder sweep last ran.
    ///
    /// The sweep reads `config.toml`, reads the fired log, and scans
    /// the property map. The event loop ticks every 750ms normally and
    /// every **16ms** while an index rebuild is pending, plus once per
    /// keystroke, so running it unthrottled meant two disk reads per
    /// keypress. `remind::` resolves to the minute, so a sweep every
    /// `REMINDER_SWEEP_INTERVAL` is as timely as the schedule can be.
    pub(crate) last_reminder_sweep: Option<std::time::Instant>,

    /// Block ids currently rendered collapsed (children hidden) in
    /// the outline. Hydrated from `workspace.tree().is_collapsed(_)`
    /// on every `load_current`, so the local mirror always tracks
    /// the op log's authoritative view.
    ///
    /// Source of truth is the op log (`Op::SetCollapsed`); this
    /// `HashSet` is the fast-path the renderer + nav helpers consult
    /// to skip hidden subtrees. Toggling goes through
    /// `outl_actions::toggle_block_collapsed`, which generates an
    /// `Op::SetCollapsed` and applies it via `Workspace::apply`. We
    /// patch this `HashSet` optimistically and re-sync from the
    /// workspace after the apply returns.
    pub(crate) collapsed: HashSet<NodeId>,

    /// Flat DFS-preorder map from the outline's flat index (the
    /// `cursor` the render walk maintains, also `App.selected`) to
    /// the block's `NodeId`. Populated on every `load_current` from
    /// the freshly-read sidecar's `blocks` list (which is itself in
    /// DFS preorder by construction).
    ///
    /// The render walk needs an id-by-position lookup to consult
    /// `collapsed`; `outl-md::parse::OutlineNode` does not carry the
    /// id, and going through the workspace index every step would be
    /// O(N) per render. This vector is cheap to (re)build and stays
    /// in sync with `page.blocks` because both are reconstructed
    /// together in `load_current_no_autorun`.
    pub(crate) id_by_flat: Vec<NodeId>,

    /// `hidden_by_collapse[i]` is `true` when the i-th flat block
    /// has at least one ancestor whose id is in [`Self::collapsed`].
    /// Used by `step_forward`/`step_backward` to skip past folded
    /// subtrees so `j`/`k` never leave the user pointing at an
    /// invisible block.
    ///
    /// Recomputed whenever `collapsed` changes
    /// (`recompute_hidden_by_collapse`).
    pub(crate) hidden_by_collapse: Vec<bool>,

    /// Where the cursor lives — outline (default) or inside the inline
    /// backlinks section. Reset to `Focus::Outline` whenever the view
    /// changes (page open, journal navigation, etc).
    pub(crate) focus: Focus,

    /// Zoom / focus stack (Roam/Workflowy "zoom into a block"). Each
    /// entry is the DFS path (`Vec<usize>` of child indices into
    /// `page.blocks`) of a block the user zoomed into; the **top** of
    /// the stack is the current render root. Empty = the whole page is
    /// shown (the default).
    ///
    /// `z i` pushes the selected block's path; `z o` pops one level.
    /// The render walk (`view::outline`) draws only the subtree at the
    /// top path, and `j`/`k` navigation is confined to that subtree.
    /// `selected` / `id_by_flat` stay whole-page flat indices, so the
    /// zoom is purely a render + navigation window — editing still
    /// operates on the full `ParsedPage`.
    pub(crate) zoom_stack: Vec<Vec<usize>>,

    /// `[` / `]` back / forward stacks; see `actions::nav::history`.
    pub(crate) nav: crate::actions::nav::history::NavState,

    /// First visible line of the outline (vertical scroll offset). The
    /// view module keeps this in sync with `selected` — when navigation
    /// pushes the selection off-screen, this advances so the cursor
    /// stays inside the viewport.
    pub(crate) scroll_y: u16,
    /// Last rendered viewport height for the outline area, in lines.
    /// `Ctrl+D` / `Ctrl+U` / `PgDn` / `PgUp` use this to jump by a
    /// page or half-page. Updated by [`crate::view::render_main`].
    pub(crate) viewport_height: u16,

    /// The outline widget's on-screen rectangle (borders included) from
    /// the last frame. `None` until the first render. Mouse events map a
    /// `(column, row)` back to a block through this + [`Self::scroll_y`].
    /// Updated by [`crate::view::render_main`].
    pub(crate) outline_area: Option<ratatui::layout::Rect>,
    /// Visual-line → flat-block-index map for the last frame, one entry
    /// per block in DFS order as `(start_visual_line, flat_index)` with
    /// `start_visual_line` ascending. A click resolves to the block with
    /// the greatest `start_visual_line` not past the clicked line.
    /// Rebuilt every render by [`crate::view::outline::render_outline`].
    pub(crate) block_starts: Vec<(usize, usize)>,
    /// Number of visual lines the outline itself occupied last frame
    /// (excludes the inline backlinks section appended after it). A
    /// click below this is outside the navigable outline and is ignored.
    pub(crate) outline_line_count: usize,
    /// Flat index where a left-button drag began (mouse selection
    /// anchor). `Some` between mouse-down and mouse-up; drives whether a
    /// release copies a Visual range or just leaves a click-selection.
    pub(crate) mouse_anchor: Option<usize>,

    /// Last-seen mtime of the page file on disk. Set by `load_current`
    /// and `save`; consulted by the polling loop so external edits
    /// (e.g. `nvim` saving the same `.md`) are picked up automatically.
    pub(crate) last_mtime: Option<SystemTime>,

    /// Wall-clock instant of the last successful save (or initial
    /// load). The header renders `⟳ {N}s ago` against this so the user
    /// has a glanceable freshness indicator. `None` means "never saved
    /// in this session" — the header chip is hidden in that case.
    pub(crate) last_saved_at: Option<Instant>,

    /// When the in-memory `page` AST first diverged from disk without a
    /// `persist()` yet — i.e. the "dirty since" mark for the coalesced
    /// commit.
    ///
    /// The edit hot path ([`App::save`]) only sets this and repaints;
    /// the heavy `render → write → reconcile_md → fsync` work
    /// ([`App::persist`]) is drained by [`App::flush_pending_save`] the
    /// moment the event loop goes idle (no keystroke waiting) — so a
    /// burst of edits (`Esc o … Esc o …`) never blocks input on a
    /// per-commit fsync; they coalesce into one persist when the user
    /// pauses. A hard cap ([`crate::runtime::MAX_SAVE_DEFER`]) forces a
    /// flush even mid-burst so an unsaved edit can't linger, and every
    /// path that reads persisted state (navigation, peer reload, quit,
    /// a `call:` re-run) flushes first. `None` == in sync with disk.
    pub(crate) dirty_since: Option<Instant>,

    /// Snapshots of the page AST taken before each structural mutation.
    /// `u` pops back one step; `Ctrl+R` re-pushes. Bounded — see
    /// [`MAX_HISTORY`] — so a long session can't blow memory.
    pub(crate) undo: Vec<HistorySnapshot>,
    /// Forward history: filled by `undo`, drained by `redo`.
    pub(crate) redo: Vec<HistorySnapshot>,

    /// Active color palette. Mutable so commands like `:theme dracula`
    /// can swap it at runtime without restarting the binary.
    pub(crate) theme: Theme,

    /// Registered code-block runtimes (`lisp`, `echo`, …). Used by
    /// `gx` / `:run`. Built once at startup; cheap to clone but we keep
    /// one instance per App.
    pub(crate) exec_registry: RuntimeRegistry,

    /// Registered slash / palette commands (`prop`, `search`, …).
    /// Built once at startup with the shipped commands; plugins
    /// contribute their commands through the separate `plugin_host`
    /// (see `slash_candidates`). Driving registry for both `/`
    /// and `:` overlays.
    pub(crate) command_registry: crate::commands::CommandRegistry,

    /// JS plugin runtime, loaded from `<root>/.outl/plugins/` at boot.
    ///
    /// `None` only on the rare path where the host couldn't be built at
    /// all; a host that simply found no plugins is still `Some` and
    /// empty. Plugins are **best-effort**: a load failure never blocks
    /// the TUI. The host contributes slash commands (concatenated into
    /// the slash menu) and runs `onOp` hooks after every mutation via
    /// [`App::run_plugin_op_hooks`].
    ///
    /// Not `Send` (the Boa context is single-thread), which is fine —
    /// the TUI is single-threaded on the main loop, so the host lives
    /// directly in `App` with no `Arc`/`Mutex`.
    pub(crate) plugin_host: Option<outl_plugins::PluginHost>,

    /// What this device remembers about each plugin that was stopped, crashed
    /// or hung. Lives for the process: `Drop` of the quit guard in the event
    /// loop clears the turn markers on a normal exit.
    pub(crate) plugin_health: outl_plugins::health::HealthStore,

    /// Whether `contributes.bootstrap` commands already ran for the
    /// current host. Reset whenever the host is rebuilt, so bootstrap
    /// runs once per fresh load. See `actions/plugin_timers.rs`.
    pub(crate) bootstrap_done: bool,

    /// `(plugin_id, command_id)` of background (timer / bootstrap) runs
    /// whose last attempt failed. A failure toasts only on the
    /// transition into this set, not on every tick.
    pub(crate) failing_background_commands: std::collections::HashSet<(String, String)>,

    /// Pre-computed content-transformer output for the current view,
    /// keyed by block `NodeId`. A block whose text is a single code
    /// fence (`` ```<lang> `` … `` ``` ``) whose `lang` a loaded plugin
    /// claims as a `text` transformer gets its body run through
    /// [`outl_plugins::PluginHost::transform_block`] **at load time**
    /// (in `recompute_transforms`), and the resulting text/markdown is
    /// stashed here.
    ///
    /// Why pre-compute: `transform_block` is `&mut self` (it runs the
    /// Boa engine) and the outline render walk only has `&App`, so the
    /// transform cannot happen during render. It would also be wrong to
    /// run JS once per frame. This map turns the render path into a pure
    /// `HashMap` lookup keyed by `id_by_flat[cursor]`.
    ///
    /// Only `kind == "text"` results land here — `rich` (HTML for a GUI
    /// iframe) has no meaning in a terminal and is ignored. Rebuilt
    /// whenever the AST is (every `load_current_no_autorun`); a block
    /// being edited (cursor on it) renders raw regardless of an entry
    /// here, so the user always sees and edits the real fence source.
    pub(crate) transform_cache: HashMap<NodeId, String>,
    pub(crate) plugin_view: crate::actions::plugin_page_view::PluginViewState,
}

impl Drop for App {
    /// Flush a materialized-state snapshot on shutdown so the next open
    /// (this TUI, the CLI, or a peer client sharing the workspace) boots
    /// from it instead of replaying the entire op log (#109). This is the
    /// only path that guarantees a snapshot for a workspace that never
    /// crosses the in-band background threshold. Best-effort — a snapshot
    /// is only a cache, so a failure is logged and swallowed — and it
    /// joins any in-flight background writer so we don't race the exit.
    fn drop(&mut self) {
        self.workspace.wait_for_snapshots();
        if let Err(e) = self.workspace.save_snapshot() {
            tracing::warn!("snapshot flush on exit failed (non-fatal): {e}");
        }
    }
}
