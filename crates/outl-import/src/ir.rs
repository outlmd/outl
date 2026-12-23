//! Typed intermediate representation every adapter targets.
//!
//! The IR is deliberately minimal: a construct only gets a variant
//! when the emitter must *transform or resolve* it. Anything that is
//! already valid outl markdown (`[[page]]`, `#tag`, `**bold**`,
//! plain links) travels inside [`Inline::Text`] verbatim — outl's own
//! parser tokenizes it after emission, so nothing is lost by keeping
//! it opaque here.

use chrono::{DateTime, NaiveDate, Utc};

/// A whole parsed source graph.
#[derive(Debug, Default)]
pub struct ImportGraph {
    /// Every page, journal or named.
    pub pages: Vec<ImportPage>,
    /// Files referenced by the pages that should be pulled into the
    /// workspace's `assets/` dir. The adapter records each one and drops a
    /// placeholder ([`asset_placeholder`]) in the page text; emit (which
    /// has the destination root) copies / downloads the bytes and rewrites
    /// the placeholder to the final `[name](assets/<hash>.<ext>)` link.
    pub assets: Vec<AssetRef>,
    /// Property key under which the emitter writes each page's and
    /// block's source id ([`ImportPage::source_uid`], [`ImportBlock::uid`]),
    /// so a later sync can map outl blocks back to the source. `None`
    /// writes none. Roam sets `roam-uid` under `--keep-source-ids`.
    pub source_uid_key: Option<&'static str>,
}

/// A file a source page references, to be imported into `assets/`.
#[derive(Debug, Clone)]
pub struct AssetRef {
    /// Where the bytes come from.
    pub source: AssetSource,
    /// Link label — the file's display name.
    pub display_name: String,
    /// The exact original link text, restored verbatim when the asset
    /// can't be pulled (missing local file, failed download) so a broken
    /// reference still round-trips instead of vanishing.
    pub original: String,
}

/// Where an imported asset's bytes come from.
#[derive(Debug, Clone)]
pub enum AssetSource {
    /// An absolute path to a local file (Logseq graph, Obsidian vault).
    Local(std::path::PathBuf),
    /// A remote URL to download (Roam's firebase-hosted images).
    Remote(String),
    /// Bytes the source file carries itself (an Evernote `<resource>`).
    Inline {
        /// The decoded file.
        bytes: Vec<u8>,
        /// Media type, used when the name has no extension.
        mime: Option<String>,
    },
}

/// The inert placeholder an adapter emits in place of an asset link at
/// index `idx` in [`ImportGraph::assets`]. emit rewrites it once the file
/// is pulled. Distinct marker family from the ref/embed placeholders so
/// the substitution passes never collide.
pub fn asset_placeholder(idx: usize) -> String {
    format!("(({ASSET_PLACEHOLDER_PREFIX}{idx}))")
}

/// Marker prefix inside an [`asset_placeholder`].
pub const ASSET_PLACEHOLDER_PREFIX: &str = "outl-import-asset:";

/// UID marker prefix of the interim block-ref form.
pub const PLACEHOLDER_PREFIX: &str = "outl-import:";

/// UID marker prefix of the interim embed form. Distinct from
/// [`PLACEHOLDER_PREFIX`] so the resolve pass knows ref-vs-embed from
/// the marker itself — sniffing the preceding `!` would misclassify a
/// user's text that happens to end in `!` glued to a ref
/// (`Done!((uid))`).
pub const PLACEHOLDER_EMBED_PREFIX: &str = "outl-import-embed:";

/// Interim block-ref form.
///
/// Lives here, beside [`asset_placeholder`], because two stages emit
/// it: `emit::render` for a [`Inline::BlockRef`] in block text, and an
/// adapter for a ref inside a **property value**, which never reaches
/// the inline tokenizer (a Logseq `related:: ((uuid))` is a property,
/// not prose). Both forms are rewritten by the same resolve pass, so
/// the spelling needs one owner.
pub fn placeholder_ref(uid: &str) -> String {
    format!("(({PLACEHOLDER_PREFIX}{uid}))")
}

/// Interim embed form. The leading `!` is already the final outl
/// syntax — resolve only rewrites the `((…))` part.
pub fn placeholder_embed(uid: &str) -> String {
    format!("!(({PLACEHOLDER_EMBED_PREFIX}{uid}))")
}

/// Where a page lands in the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageName {
    /// A daily note → `journals/YYYY-MM-DD.md`, no `title::`.
    Journal(NaiveDate),
    /// A named page → `pages/<slug>.md` with `title:: <name>`.
    Named(String),
}

/// One page of the source graph.
#[derive(Debug)]
pub struct ImportPage {
    /// Journal date or human title.
    pub name: PageName,
    /// Page-level `key:: value` properties (excluding `title::`,
    /// which the emitter owns).
    pub props: Vec<(String, String)>,
    /// Page body — outline tree or free markdown.
    pub body: PageBody,
    /// On-disk file stem override for named pages. Adapters with
    /// their own collision policy (Obsidian's path-derived suffixes)
    /// set it; `None` lets the emitter slugify the title.
    pub stem_override: Option<String>,
    /// Source page creation timestamp (kept only with
    /// `--preserve-timestamps`, same policy as [`ImportBlock::created`]).
    pub created: Option<DateTime<Utc>>,
    /// Source page last-edit timestamp (same policy).
    pub edited: Option<DateTime<Utc>>,
    /// Source page id (Roam's page `uid`), written only when
    /// [`ImportGraph::source_uid_key`] is set.
    pub source_uid: Option<String>,
}

/// Page body shapes.
#[derive(Debug)]
pub enum PageBody {
    /// Structured outline (Roam, Logseq) — every block typed, refs
    /// resolvable, DFS-mapped to sidecar entries.
    Outline(Vec<ImportBlock>),
    /// Free markdown already valid in outl's dialect (Obsidian) —
    /// emitted verbatim after the property header. outl's permissive
    /// parser owns the block structure downstream; no UIDs, so the
    /// resolve pass never targets these pages.
    Raw(String),
}

/// One outline block.
///
/// `Clone` because a Logseq block template is lifted into its own page
/// by copying the carrier's subtree (`adapters::logseq::templates`) —
/// the source block stays where the user put it.
#[derive(Debug, Default, Clone)]
pub struct ImportBlock {
    /// Source UID (Roam `uid`, Logseq `id::`). The key the resolve
    /// pass uses to mint `((blk-XXXXXX))` handles.
    pub uid: Option<String>,
    /// Block body.
    pub content: BlockContent,
    /// Child blocks.
    pub children: Vec<ImportBlock>,
    /// Task state, when the source marked one.
    pub task: Option<TaskState>,
    /// Heading level 1–6 (Roam's `heading` attribute, ENML `<h1>`–`<h6>`),
    /// emitted as a markdown `#` prefix.
    pub heading: Option<u8>,
    /// Folded in the source → lands as `Op::SetCollapsed`.
    pub collapsed: bool,
    /// Block-level `key:: value` properties — emitted as continuation
    /// property lines, not child blocks.
    pub props: Vec<(String, String)>,
    /// Source creation timestamp (kept only with
    /// `--preserve-timestamps`).
    pub created: Option<DateTime<Utc>>,
    /// Source last-edit timestamp (same policy).
    pub edited: Option<DateTime<Utc>>,
}

impl ImportBlock {
    /// Blocks in this subtree, itself included: an adapter's half of the
    /// reconciliation denominator.
    pub(crate) fn subtree_len(&self) -> usize {
        1 + self.children.iter().map(Self::subtree_len).sum::<usize>()
    }
}

/// Block body shapes.
#[derive(Debug, Clone)]
pub enum BlockContent {
    /// Regular text, tokenized. `Text` runs may contain newlines —
    /// the emitter renders them as continuation lines.
    Inline(Vec<Inline>),
    /// A fenced code block (` ```lang … ``` `).
    Code {
        /// Fence info-string, if any.
        lang: Option<String>,
        /// Fence body, without the fence lines.
        body: String,
    },
    /// Content the adapter could not confidently tokenize — preserved
    /// byte-for-byte. Never drop user content.
    Verbatim(String),
}

impl Default for BlockContent {
    fn default() -> Self {
        Self::Inline(Vec::new())
    }
}

/// Inline tokens — only what the emitter must transform or resolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    /// Verbatim run, already valid outl markdown.
    Text(String),
    /// `` `code` `` span — protected from dialect rewrites.
    CodeSpan(String),
    /// `((uid))` block reference, optionally aliased
    /// (`[alias](((uid)))`). Resolved to `((blk-XXXXXX))`.
    BlockRef {
        /// Source UID.
        uid: String,
        /// Display alias, when the source had one.
        alias: Option<String>,
    },
    /// `{{embed}}` of a block or page.
    Embed(EmbedTarget),
    /// A `{{…}}` component with no outl equivalent — preserved
    /// verbatim and counted in the report.
    Component {
        /// Classified kind (for the report).
        kind: ComponentKind,
        /// The raw source text, braces included.
        raw: String,
    },
}

/// What an embed points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbedTarget {
    /// Block embed → `!((blk-XXXXXX))`.
    Block(String),
    /// Page embed → `![[Page]]` (issue #190). The name is spelled
    /// verbatim, so this target needs no resolve pass — unlike
    /// [`EmbedTarget::Block`], whose handle does not exist until the
    /// sidecar is stamped.
    Page(String),
}

/// Component classification. `Query` is the only kind the pipeline
/// treats structurally (whole-block queries may translate to a
/// ` ```query ` fence); everything else is verbatim passthrough and
/// the *report key* carries the taxonomy (`table`, `latex`, …).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentKind {
    /// `{{query}}` — may translate; counted where the decision lands.
    Query,
    /// Any other component — preserved verbatim, counted by name.
    Other,
}

/// Task states across supported sources. Roam only emits
/// `Todo`/`Done`; the rest are Logseq's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    /// Open task.
    Todo,
    /// In progress (Logseq `DOING`).
    Doing,
    /// Scheduled for today (Logseq `NOW`).
    Now,
    /// Deferred (Logseq `LATER`).
    Later,
    /// Blocked (Logseq `WAITING`).
    Waiting,
    /// Completed.
    Done,
    /// Abandoned (Logseq `CANCELED`).
    Canceled,
}

impl TaskState {
    /// The outl text prefix this state maps to.
    ///
    /// `DOING` and `NOW` both land on outl's `DOING`: outl has one
    /// started-state, and Logseq's two differ only in whether the
    /// user's workflow calls it now or in progress. `NOW` keeps a
    /// `state::` property so the distinction is still readable.
    pub fn outl_prefix(self) -> &'static str {
        match self {
            Self::Todo | Self::Later | Self::Waiting => "TODO",
            Self::Doing | Self::Now => "DOING",
            Self::Done | Self::Canceled => "DONE",
        }
    }

    /// Extra `state::` property preserving the source nuance, when the
    /// outl prefix alone is lossy.
    ///
    /// `Doing` dropped off this list when outl grew a `DOING` prefix —
    /// the prefix now carries the whole meaning, so a property would
    /// be a second, queryable-but-divergent copy of it.
    pub fn state_prop(self) -> Option<&'static str> {
        match self {
            Self::Todo | Self::Doing | Self::Done => None,
            Self::Now => Some("now"),
            Self::Later => Some("later"),
            Self::Waiting => Some("waiting"),
            Self::Canceled => Some("canceled"),
        }
    }

    /// Report key (source-side state name).
    pub fn report_key(self) -> &'static str {
        match self {
            Self::Todo => "TODO",
            Self::Doing => "DOING",
            Self::Now => "NOW",
            Self::Later => "LATER",
            Self::Waiting => "WAITING",
            Self::Done => "DONE",
            Self::Canceled => "CANCELED",
        }
    }
}
