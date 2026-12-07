//! The synced backlinks view (RFC 0683): the page's filter, the sort order
//! and the three section folds. The single owner (D6) of reading and writing
//! all five.
//!
//! ## Where it lives
//!
//! Each value is an `Op::SetProp` under a hidden key
//! ([`outl_md::view_state`]), so it converges through the op log like any
//! property: last write wins by HLC, one `ops-<actor>.jsonl` per device, no
//! shared file. The filter sits on the **page root**. The order and the
//! three folds sit on `NodeId::root()`, which routes `Route::Global` even in
//! a per-page-shard workspace. That is the first production `SetProp` on the
//! root: no renderer projects it, `is_page_model_key` hides the keys
//! everywhere else, and `outl doctor` exempts the root from its
//! "never created here" check.
//!
//! Every value is a `PropValue::List([Text(s)])`. A `List` has no `.md`
//! syntax (`renderable_prop_value` returns `None`), so an old binary that
//! does not know the key still never writes it into a page. A bare `Text`
//! (what an old binary's property editor would write) reads as unset.
//!
//! ## Rules
//!
//! - **Reads are one hash lookup** (`tree.property`), never `properties_of`
//!   (root invariant 15). An unset, mistyped or unparseable value reads as
//!   the default, never as an error and never as a write (D4).
//! - **Writes happen only on an explicit user action**, and only when the
//!   effective value changes: a repeated click appends nothing.
//! - A write never touches the `.md` or the sidecar, so it goes through
//!   `Workspace::apply` like `set_block_collapsed`, not `commit_page`.
//! - The filter write is a compare-and-set that takes the already
//!   reconciled value and no page metas: the signature is what keeps the
//!   `O(pages)` name table out of the workspace lock.

use outl_config::BacklinksOrder;
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;
use serde::{Deserialize, Serialize};

use crate::backlinks_filter::BacklinkFilter;
use crate::error::ActionError;
use crate::page::set_property;

pub use outl_md::view_state::{
    is_view_state_key, BACKLINKS_FILTER_KEY, BACKLINKS_ORDER_KEY, SECTION_FOLD_BACKLINKS_KEY,
    SECTION_FOLD_NAMESPACE_MENTIONS_KEY, SECTION_FOLD_NESTED_PAGES_KEY, VIEW_STATE_KEYS,
};

/// A foldable section under the page. Wire values are the TS
/// `FoldableSection`: `"backlinks"`, `"nested-pages"`, `"namespace-mentions"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FoldSection {
    /// The Backlinks section.
    Backlinks,
    /// The Nested pages section.
    NestedPages,
    /// The Mentions section.
    NamespaceMentions,
}

impl FoldSection {
    /// Every section.
    pub const ALL: [FoldSection; 3] = [
        FoldSection::Backlinks,
        FoldSection::NestedPages,
        FoldSection::NamespaceMentions,
    ];

    /// The workspace key that stores this section's fold.
    pub fn key(self) -> &'static str {
        match self {
            FoldSection::Backlinks => SECTION_FOLD_BACKLINKS_KEY,
            FoldSection::NestedPages => SECTION_FOLD_NESTED_PAGES_KEY,
            FoldSection::NamespaceMentions => SECTION_FOLD_NAMESPACE_MENTIONS_KEY,
        }
    }

    /// Backlinks open, Nested pages open, Mentions folded.
    pub fn default_folded(self) -> bool {
        matches!(self, FoldSection::NamespaceMentions)
    }
}

/// Which sections are folded (`true` = folded).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionFolds {
    /// Backlinks.
    pub backlinks: bool,
    /// Nested pages.
    pub nested_pages: bool,
    /// Mentions.
    pub namespace_mentions: bool,
}

impl Default for SectionFolds {
    fn default() -> Self {
        Self {
            backlinks: FoldSection::Backlinks.default_folded(),
            nested_pages: FoldSection::NestedPages.default_folded(),
            namespace_mentions: FoldSection::NamespaceMentions.default_folded(),
        }
    }
}

impl SectionFolds {
    fn get(&self, section: FoldSection) -> bool {
        match section {
            FoldSection::Backlinks => self.backlinks,
            FoldSection::NestedPages => self.nested_pages,
            FoldSection::NamespaceMentions => self.namespace_mentions,
        }
    }
}

/// Outcome of the filter compare-and-set.
#[derive(Debug, Clone, PartialEq)]
pub enum FilterWrite {
    /// An op was appended.
    Written,
    /// The stored value already equals the requested one.
    Unchanged,
    /// The stored value moved since the caller read it (its own concurrent
    /// set, or a peer reload swapped the workspace). Carries the value now
    /// stored; the caller re-runs `reconcile_for_write` against it, with no
    /// lock held.
    Stale(BacklinkFilter),
}

fn encode(s: String) -> PropValue {
    PropValue::List(vec![PropValue::Text(s)])
}

/// Exactly `List([Text(s)])`; anything else (a bare `Text` included) is
/// `None`, which every reader turns into the default.
fn decode(value: &PropValue) -> Option<&str> {
    match value {
        PropValue::List(items) => match items.as_slice() {
            [PropValue::Text(s)] => Some(s),
            _ => None,
        },
        _ => None,
    }
}

fn read<'w>(ws: &'w Workspace, node: NodeId, key: &str) -> Option<&'w str> {
    decode(ws.tree().property(node, key)?)
}

fn write(
    ws: &mut Workspace,
    hlc: &HlcGenerator,
    node: NodeId,
    key: &str,
    value: Option<String>,
) -> Result<(), ActionError> {
    set_property(ws, hlc, node, key, value.map(encode))
}

/// The page's stored filter. Unset, wrong shape or unparseable: empty.
pub fn backlinks_filter(ws: &Workspace, page: NodeId) -> BacklinkFilter {
    read(ws, page, BACKLINKS_FILTER_KEY)
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default()
}

/// The workspace's stored order, `None` when unset: the caller applies the
/// `[display] backlinks_order` config default.
pub fn backlinks_order(ws: &Workspace) -> Option<BacklinksOrder> {
    match read(ws, NodeId::root(), BACKLINKS_ORDER_KEY)? {
        "newest" => Some(BacklinksOrder::Newest),
        "oldest" => Some(BacklinksOrder::Oldest),
        _ => None,
    }
}

/// Which sections are folded. Unset or unparseable: the section's default.
pub fn section_folds(ws: &Workspace) -> SectionFolds {
    let folded = |s: FoldSection| match read(ws, NodeId::root(), s.key()) {
        Some("true") => true,
        Some("false") => false,
        _ => s.default_folded(),
    };
    SectionFolds {
        backlinks: folded(FoldSection::Backlinks),
        nested_pages: folded(FoldSection::NestedPages),
        namespace_mentions: folded(FoldSection::NamespaceMentions),
    }
}

/// Compare-and-set the page's filter. Takes the already reconciled value,
/// never metas or a scope. Writes iff `stored == expected && next != stored`;
/// an empty `next` removes the key.
pub fn set_backlinks_filter(
    ws: &mut Workspace,
    hlc: &HlcGenerator,
    page: NodeId,
    expected: &BacklinkFilter,
    next: &BacklinkFilter,
) -> Result<FilterWrite, ActionError> {
    let stored = backlinks_filter(ws, page);
    if stored != *expected {
        return Ok(FilterWrite::Stale(stored));
    }
    if stored == *next {
        return Ok(FilterWrite::Unchanged);
    }
    let value = if next.is_empty() {
        None
    } else {
        // A filter is plain strings and bools: serialization cannot fail.
        serde_json::to_string(next).ok()
    };
    write(ws, hlc, page, BACKLINKS_FILTER_KEY, value)?;
    Ok(FilterWrite::Written)
}

/// Set the workspace's order. `Ok(true)` iff an op was appended. An unset
/// key is written even when `order` equals this device's config default:
/// another device's default may differ.
pub fn set_backlinks_order(
    ws: &mut Workspace,
    hlc: &HlcGenerator,
    order: BacklinksOrder,
) -> Result<bool, ActionError> {
    if backlinks_order(ws) == Some(order) {
        return Ok(false);
    }
    let text = match order {
        BacklinksOrder::Newest => "newest",
        BacklinksOrder::Oldest => "oldest",
    };
    write(
        ws,
        hlc,
        NodeId::root(),
        BACKLINKS_ORDER_KEY,
        Some(text.into()),
    )?;
    Ok(true)
}

/// Fold or unfold one section. `Ok(true)` iff an op was appended; defaults
/// are constants, so comparing the effective value is safe.
pub fn set_section_folded(
    ws: &mut Workspace,
    hlc: &HlcGenerator,
    section: FoldSection,
    folded: bool,
) -> Result<bool, ActionError> {
    if section_folds(ws).get(section) == folded {
        return Ok(false);
    }
    write(
        ws,
        hlc,
        NodeId::root(),
        section.key(),
        Some(folded.to_string()),
    )?;
    Ok(true)
}

/// The sentence `key_rejection` shows when a user tries to write a view-state
/// key as a property: one per key, naming the real control and where it
/// exists, because the caller may be the CLI or MCP where no header exists.
pub fn view_state_rejection(key: &str) -> Option<&'static str> {
    Some(match key {
        BACKLINKS_FILTER_KEY => {
            "`outl-backlinks-filter` is the page's backlinks filter. Change it with the Filter button above the backlinks in the desktop app, or remove a part with × in the phone app."
        }
        BACKLINKS_ORDER_KEY => {
            "`outl-backlinks-order` is the backlinks sort. Flip it with the arrow in the Backlinks header in the desktop or phone app, or `Ctrl+O` in the terminal."
        }
        SECTION_FOLD_BACKLINKS_KEY => {
            "`outl-section-fold-backlinks` is whether the Backlinks section is folded. Click its header in the desktop app."
        }
        SECTION_FOLD_NESTED_PAGES_KEY => {
            "`outl-section-fold-nested-pages` is whether the Nested pages section is folded. Click its header in the desktop app or the phone app."
        }
        SECTION_FOLD_NAMESPACE_MENTIONS_KEY => {
            "`outl-section-fold-namespace-mentions` is whether the Mentions section is folded. Click its header in the desktop app or the phone app."
        }
        _ => return None,
    })
}

/// [`crate::property::key_rejection`] for a write whose target is known to hold the synced
/// view state or not. The view-state keys are page-model keys only on a
/// page root and on `NodeId::root()` (that is where `project_blocks` hides
/// them); on an ordinary block they are an ordinary property.
pub fn key_rejection_in(key: &str, holds_view_state: bool) -> Option<String> {
    if key.is_empty() {
        return Some("property key cannot be empty".to_string());
    }
    if key.chars().any(char::is_whitespace) {
        return Some(format!(
            "`{key}` cannot be a property key: keys cannot contain spaces (try `{}`)",
            key.split_whitespace().collect::<Vec<_>>().join("-")
        ));
    }
    if holds_view_state {
        if let Some(why) = view_state_rejection(key) {
            return Some(why.to_string());
        }
    }
    if !is_view_state_key(key) && crate::tree::is_page_model_key(key) {
        return Some(format!(
            "`{key}` defines the page and cannot be edited as a property; rename the page instead"
        ));
    }
    None
}

/// Whether `node` is where the view-state keys live: a page root (it has a
/// `page-slug`) or the workspace root.
pub fn holds_view_state(ws: &Workspace, node: outl_core::id::NodeId) -> bool {
    node == outl_core::id::NodeId::root()
        || ws.tree().property(node, crate::page::SLUG_KEY).is_some()
}

/// [`key_rejection_in`] for a write on `node`.
pub fn key_rejection_on(ws: &Workspace, node: outl_core::id::NodeId, key: &str) -> Option<String> {
    key_rejection_in(key, holds_view_state(ws, node))
}

/// Whether every op the log gained after its first `len` ops (the last of
/// which carried `last_ts`) is a view-state write.
///
/// Such ops change no `.md`, so an index built from disk before them is
/// still right. `false` when the first `len` ops are not the ones the
/// caller saw (a peer op landed in the middle, or the log was swapped).
pub fn only_view_state_ops_since(
    ws: &Workspace,
    len: usize,
    last_ts: Option<outl_core::hlc::Hlc>,
) -> bool {
    let log = ws.log();
    let same_head = match len.checked_sub(1) {
        None => true,
        Some(i) => log.get(i).map(|op| op.ts) == last_ts,
    };
    same_head
        && (len..log.len()).all(|i| {
            matches!(log.get(i).map(|op| &op.op),
                Some(outl_core::op::Op::SetProp { key, .. }) if is_view_state_key(key))
        })
}

#[cfg(test)]
mod tests;
