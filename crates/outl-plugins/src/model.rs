//! Data that crosses the JS ↔ host boundary.
//!
//! The plugin runtime is **describe → apply**: the JS side reads from a
//! pre-computed [`ReadModel`] and emits [`HostIntent`]s into a buffer; the host
//! (which holds `&mut Workspace`) drains the buffer and applies each intent
//! through `outl-actions`. Nothing here borrows the workspace — every type is
//! owned and `serde`-serializable so it can be handed to Boa as plain JSON.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::permission::Permission;

/// What a content transformer returned for a block: how to render it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransformResult {
    /// `"text"` (content is text/markdown the client renders normally) or
    /// `"rich"` (content is HTML the GUI client runs in a sandboxed iframe).
    pub kind: String,
    /// The rendered content (text or HTML, per `kind`).
    pub content: String,
}

/// A read-only snapshot the JS side queries during a turn. Built by the host
/// before invoking a command or dispatching an op.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReadModel {
    /// Every block in the workspace with its text and todo state.
    pub blocks: Vec<BlockView>,
    /// Every page (and journal) by slug.
    pub pages: Vec<PageView>,
    /// Every template (pages with a non-empty `template::` property).
    pub templates: Vec<TemplateView>,
    /// The op currently being dispatched, when inside an `onOp` turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<LogOpView>,
    /// Today's journal slug (`YYYY-MM-DD`, local date), the answer behind
    /// `ctx.page.today()`. Computed once per snapshot by the same owner the
    /// clients use for "today's journal".
    #[serde(default)]
    pub today: String,
}

/// A block as the JS side sees it. `id` is an opaque ULID string the plugin
/// never constructs — it only echoes ids back in intents.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockView {
    /// Opaque block id (stringified `NodeId`).
    pub id: String,
    /// Body text **without** the TODO/DONE prefix.
    pub text: String,
    /// `"TODO"`, `"DONE"`, or absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub todo: Option<String>,
    /// Parent block id, or `null` when the block is a top-level child of its
    /// page (its parent is the page root, which plugins never address). Lets a
    /// plugin reconstruct hierarchy from a `query` — e.g. tell an anchor block
    /// from its children.
    pub parent: Option<String>,
    /// Slug of the page this block belongs to.
    pub page: String,
    /// The block's properties (`key:: value`), minus keys outl keeps for
    /// itself. Omitted from the JSON when empty so a snapshot of a graph with
    /// few properties costs nothing extra.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub props: std::collections::BTreeMap<String, String>,
}

/// A page as the JS side sees it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageView {
    /// Stable slug.
    pub slug: String,
    /// Human title.
    pub title: String,
    /// `"page"` or `"journal"`.
    pub kind: String,
    /// The page's properties (`key:: value`), minus keys outl keeps for
    /// itself. Omitted from the JSON when empty.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub props: std::collections::BTreeMap<String, String>,
}

/// A template page as the JS side sees it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateView {
    /// Invocation name (the value of `template::`).
    pub name: String,
    /// Page slug.
    pub slug: String,
    /// Declared parameter names (empty for structural templates).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<String>,
}

/// The op being dispatched to `onOp`, projected to a stable JS shape. This is a
/// projection, not a mirror of the Rust `Op` enum.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogOpView {
    /// Coarse op kind: `"Create" | "Move" | "Edit" | "SetProp" | "SetCollapsed"`.
    pub kind: String,
    /// The node the op touched (stringified `NodeId`).
    pub node: String,
    /// New text body, present for `Edit` ops (TODO/DONE prefix stripped).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Todo state after an `Edit`, when the body carried a TODO/DONE prefix.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub todo: Option<String>,
}

/// A mutation the JS side asks the host to perform. The host applies each one
/// through `outl-actions`, after checking the plugin holds the right
/// permission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum HostIntent {
    /// Replace a block's text verbatim.
    EditText {
        /// Target block id.
        node: String,
        /// New wire text (TODO/DONE prefix included if any).
        text: String,
    },
    /// Create a block as the last child of `parent`.
    CreateUnder {
        /// Parent block id.
        parent: String,
        /// Initial text.
        text: String,
    },
    /// Create a sibling right after `after`.
    CreateAfter {
        /// Anchor block id.
        after: String,
        /// Initial text.
        text: String,
    },
    /// Move a block under a page (by slug) or under another block.
    Move {
        /// Block to move.
        node: String,
        /// Where it lands.
        target: MoveTarget,
    },
    /// Cycle a block's TODO state.
    ToggleTodo {
        /// Target block id.
        node: String,
    },
    /// Delete a block (move to trash).
    Delete {
        /// Target block id.
        node: String,
    },
    /// Ensure a page exists (create it if missing). Idempotent on the slug.
    EnsurePage {
        /// Page slug to create.
        slug: String,
    },
    /// Instantiate a structural template under a target block.
    InstantiateTemplate {
        /// Template invocation name.
        name: String,
        /// Target block id to instantiate under.
        under: String,
    },
    /// Append a whole tree of blocks under a page (by slug, created if missing)
    /// or under an existing block. The host resolves each parent id *as it
    /// applies*, so a nested structure lands in a single turn — the
    /// describe→apply escape hatch for building brand-new content (a plugin
    /// can't otherwise create a page's first block, since `create` needs a
    /// parent id it has no way to obtain mid-turn).
    AppendTree {
        /// Where the tree's roots attach: a page slug or a block id.
        target: MoveTarget,
        /// Forest of nodes to create, in order.
        tree: Vec<TreeNode>,
    },
    /// Set (or clear, with `value: None`) one property on a page or a block.
    /// Keys outl keeps for itself are refused by the host with a recorded turn
    /// error (see `host::props::is_reserved_prop_key`).
    SetProp {
        /// The page (by slug) or block (by id) to write.
        target: PropTarget,
        /// Property key.
        key: String,
        /// New value; `None` clears the property.
        value: Option<String>,
    },
}

/// What a [`HostIntent::SetProp`] writes to. Untagged so the SDK emits a bare
/// `{ page }` / `{ block }` object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PropTarget {
    /// A page, by slug.
    Page {
        /// Page slug.
        page: String,
    },
    /// A block, by id.
    Block {
        /// Block id.
        block: String,
    },
}

/// What a page-view function returned: how to render a whole page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PageViewResult {
    /// HTML a GUI client runs in a persistent sandboxed iframe.
    Rich {
        /// The document.
        html: String,
    },
    /// Plain text/markdown every client can show (the TUI renders only this).
    Text {
        /// The content.
        content: String,
    },
}

/// What the host hands a `ctx.capture.onReadLater` hook: the captured URL after
/// the **host** fetched and extracted it. The plugin never chooses the URL and
/// never touches the network.
///
/// On a fetch or extract failure `error` is set, the article fields are absent
/// and `url` is still the captured one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadLaterEvent {
    /// Opaque, stable id of the capture (the inbox file's ULID). A replay after
    /// a failed delete delivers the same id, so a plugin dedupes on it.
    pub capture_id: String,
    /// The URL the user captured.
    pub url: String,
    /// Article title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Article byline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub byline: Option<String>,
    /// Site name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site_name: Option<String>,
    /// Short excerpt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    /// Words in the extracted text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_count: Option<u64>,
    /// Workspace-relative path of the content-addressed asset holding the
    /// cleaned text (`assets/<sha256>.md`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_path: Option<String>,
    /// When the capture was made, ms since the epoch.
    pub captured_at_ms: i64,
    /// Slug of the journal page of the capture day.
    pub journal: String,
    /// Why the fetch or the extraction failed, when it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A node in a tree passed to [`HostIntent::AppendTree`]: its text plus an
/// optional list of children (recursive).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeNode {
    /// Block text (TODO/DONE prefix included if any).
    pub text: String,
    /// Child nodes, created under this one. Empty for a leaf.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TreeNode>,
    /// Properties to set on the created block (`key:: value`). Checked with
    /// the same rules as `SetProp`, for the whole tree, before anything is
    /// created. A plugin cannot learn the id of a block it creates in the same
    /// turn, so this is how a new block gets its properties.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, String>,
}

impl HostIntent {
    /// The permission a plugin must hold to have this intent applied.
    pub fn required_permission(&self) -> Permission {
        // Every intent writes, so all need `write-page`. `submit-op` is the
        // companion the loader requires alongside it; we gate on the narrower
        // `write-page` here and let the loader enforce both at install.
        Permission::WritePage
    }
}

/// Destination for a [`HostIntent::Move`]. Untagged so the JS side can emit a
/// bare `{ toPage }` / `{ toParent }` object (what the SDK produces) instead of
/// an externally-tagged wrapper. Fields are renamed per-field because
/// `rename_all` on an untagged enum only touches variant names, not the inner
/// fields the JSON actually carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MoveTarget {
    /// Move under a page identified by slug (created if missing).
    ToPage {
        /// Destination page slug.
        #[serde(rename = "toPage")]
        to_page: String,
    },
    /// Move under another block.
    ToParent {
        /// Destination parent block id.
        #[serde(rename = "toParent")]
        to_parent: String,
    },
}

/// What a single JS turn produced: the intents to apply plus any user-facing
/// output. Returned by the engine, consumed by the host.
#[derive(Debug, Clone, Default)]
pub struct TurnOutput {
    /// Mutations to apply, in order.
    pub intents: Vec<HostIntent>,
    /// `console.log` / `ctx.log` lines, for the host to surface in dev tools.
    pub logs: Vec<String>,
    /// `ctx.ui.notify` messages, for the host to show the user.
    pub notifications: Vec<String>,
    /// `ctx.ui.render` payloads — author-written HTML/JS the GUI client runs in
    /// a sandboxed iframe. The engine never interprets these; it only carries
    /// the string the plugin produced (so the author, not the host, owns what
    /// the effect is).
    pub views: Vec<String>,
    /// The `ctx.writes.tag` in force when each intent was emitted, parallel to
    /// `intents`. All `None` for a plugin that never tagged.
    pub tags: Vec<Option<String>>,
    /// Intents the engine could not read at all, each with where it fell among
    /// the well-formed ones. `ctx.writes` reports them as `failed`.
    pub malformed: Vec<MalformedWrite>,
    /// The plugin called a `ctx.writes` method this turn: it opted in to the
    /// rejected-write ledger, for this turn only.
    pub writes_used: bool,
    /// The largest valid `ctx.writes.ack` of the turn, before the host clamps it.
    pub ack: Option<u64>,
    /// The turn reached a hard limit. Whatever the JS did after that, the turn
    /// is abandoned: the host records the intents as such and applies none.
    pub limit_hit: Option<crate::limits::LimitHit>,
}

/// Most rejected writes the ledger keeps per plugin, and the most unreadable
/// intents the engine keeps from one turn.
pub const MAX_LEDGER_ENTRIES: usize = 10_000;

/// Longest tag, block id, page slug, key or message the ledger keeps, in
/// characters. A plugin can hand the host any string; the ledger is the host's
/// file, so it bounds what it stores.
pub const MAX_LEDGER_FIELD_CHARS: usize = 256;

/// `s` cut to at most `max` characters.
pub fn clip(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((end, _)) => s[..end].to_string(),
        None => s.to_string(),
    }
}

/// An emitted intent that did not parse as a [`HostIntent`]. The prelude only
/// emits well-formed ones, so this is a plugin calling the bridge by hand or a
/// field of the wrong type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MalformedWrite {
    /// How many well-formed intents the turn had emitted before this one.
    pub before: usize,
    /// The tag in force when it was emitted.
    pub tag: Option<String>,
    /// The `op` it named, when that was a string.
    pub op: Option<String>,
    /// The block it addressed, when it said so.
    pub block: Option<String>,
    /// The page it addressed, when it said so.
    pub page: Option<String>,
    /// The property key, when it carried one.
    pub key: Option<String>,
    /// Why it did not parse.
    pub message: String,
}

impl MalformedWrite {
    /// Read what can be told about an intent that failed to parse, clipping
    /// every plugin-supplied string.
    pub fn from_raw(raw: &str, before: usize, tag: Option<String>, error: &str) -> Self {
        let value: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
        let text = |v: Option<&Value>| {
            v.and_then(Value::as_str)
                .map(|s| clip(s, MAX_LEDGER_FIELD_CHARS))
        };
        let target = value.get("target");
        Self {
            before,
            tag,
            op: text(value.get("op")),
            block: ["node", "parent", "after", "under"]
                .iter()
                .find_map(|k| text(value.get(*k)))
                .or_else(|| text(target.and_then(|t| t.get("block").or(t.get("toParent"))))),
            page: text(value.get("slug"))
                .or_else(|| text(target.and_then(|t| t.get("page").or(t.get("toPage"))))),
            key: text(value.get("key")),
            message: clip(error, MAX_LEDGER_FIELD_CHARS * 2),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intent_serde_uses_tagged_kebab() {
        let intent = HostIntent::Move {
            node: "01ABC".into(),
            target: MoveTarget::ToPage {
                to_page: "archive".into(),
            },
        };
        let json = serde_json::to_string(&intent).unwrap();
        assert_eq!(
            json,
            r#"{"op":"move","node":"01ABC","target":{"toPage":"archive"}}"#
        );
        let back: HostIntent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, intent);
    }

    #[test]
    fn edit_text_intent_roundtrips() {
        let intent = HostIntent::EditText {
            node: "n1".into(),
            text: "DONE x".into(),
        };
        let json = serde_json::to_string(&intent).unwrap();
        let back: HostIntent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, intent);
    }

    #[test]
    fn a_malformed_write_keeps_what_can_be_told_about_it() {
        let m = MalformedWrite::from_raw(
            r#"{"op":"set-prop","target":{"block":"b1"},"key":"k","value":5}"#,
            2,
            Some("t".into()),
            "invalid type",
        );
        assert_eq!(m.before, 2);
        assert_eq!(m.op.as_deref(), Some("set-prop"));
        assert_eq!(m.block.as_deref(), Some("b1"));
        assert_eq!(m.key.as_deref(), Some("k"));
        assert_eq!(m.tag.as_deref(), Some("t"));

        let m = MalformedWrite::from_raw(
            r#"{"op":"append-tree","target":{"toPage":"inbox"}}"#,
            0,
            None,
            "missing tree",
        );
        assert_eq!(m.page.as_deref(), Some("inbox"));
        assert_eq!(m.block, None);

        let m = MalformedWrite::from_raw("not json at all", 0, None, "e");
        assert_eq!((m.op, m.block, m.page, m.key), (None, None, None, None));
    }

    #[test]
    fn clip_cuts_on_characters_not_bytes() {
        assert_eq!(clip("héllo", 2), "hé");
        assert_eq!(clip("héllo", 10), "héllo");
        assert_eq!(clip("", 3), "");
    }

    #[test]
    fn all_intents_require_write() {
        let i = HostIntent::Delete { node: "n".into() };
        assert_eq!(i.required_permission(), Permission::WritePage);
    }

    #[test]
    fn append_tree_intent_roundtrips_with_nesting() {
        let intent = HostIntent::AppendTree {
            target: MoveTarget::ToPage {
                to_page: "ouraring/2025-11-29".into(),
            },
            tree: vec![TreeNode {
                text: "#ouraring".into(),
                props: Default::default(),
                children: vec![TreeNode {
                    text: "Sleep — 85".into(),
                    children: vec![],
                    props: Default::default(),
                }],
            }],
        };
        let json = serde_json::to_string(&intent).unwrap();
        // The JS side emits exactly this shape from ctx.page.appendTree.
        assert_eq!(
            json,
            r##"{"op":"append-tree","target":{"toPage":"ouraring/2025-11-29"},"tree":[{"text":"#ouraring","children":[{"text":"Sleep — 85"}]}]}"##
        );
        let back: HostIntent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, intent);
    }

    #[test]
    fn append_tree_all_requires_write() {
        let i = HostIntent::AppendTree {
            target: MoveTarget::ToParent {
                to_parent: "n".into(),
            },
            tree: vec![],
        };
        assert_eq!(i.required_permission(), Permission::WritePage);
    }
}
