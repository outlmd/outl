//! Example values the wire pins serialize.
//!
//! Shared by `wire_types.rs` and `wire_plugins.rs` — a `PageView` is a
//! forty-line literal and two of them would be two things to keep in
//! step, which is the shape of problem this whole directory exists to
//! remove.
#![allow(dead_code)]

use outl_actions::{Backlink, BacklinkCrumb, OutlineNode, PageKind, PageMeta, TodoState};
use outl_md::parse::{ParseWarning, ParseWarningKind};
use outl_tauri_shared::state::{DroppedEdit, MdAheadOfLog, PageView};

// --- example values ------------------------------------------------------
//
// Every optional field is populated. A `None` behind
// `skip_serializing_if` emits no key at all, so a value built with
// defaults would silently exempt exactly the fields most likely to have
// drifted.

pub fn page_meta() -> PageMeta {
    PageMeta {
        id: "01JQ0000000000000000000000".into(),
        slug: "infra".into(),
        title: "Infra".into(),
        kind: PageKind::Page,
        icon: Some("🛠".into()),
        pinned: true,
        page_type: Some("person".into()),
        aliases: vec!["Infra".into()],
    }
}

/// One namespace child row (issue #275) — the `os/linux` page seen
/// from the `os` page.
pub fn namespace_child() -> outl_actions::NamespaceChild {
    outl_actions::NamespaceChild {
        page: page_meta(),
        depth: 1,
        label: "linux".into(),
    }
}

pub fn outline_node() -> OutlineNode {
    let mut node = outline_leaf();
    // One child, so a backlink's `source_block.children` is exercised on the
    // wire (direct hits carry their subtree). No key changes: a child is the
    // same struct.
    let mut child = outline_leaf();
    child.id = "01JQ0000000000000000000002".into();
    child.text = "child of the cited block".into();
    child.todo = None;
    child.table = None;
    node.children = vec![child];
    node
}

fn outline_leaf() -> OutlineNode {
    OutlineNode {
        id: "01JQ0000000000000000000001".into(),
        text: "restarted the ingest worker".into(),
        todo: Some(TodoState::Todo),
        collapsed: true,
        properties: vec![("owner".into(), "[[avelino]]".into())],
        property_tokens: outl_actions::property_value::property_tokens(&[(
            "owner".into(),
            "[[avelino]]".into(),
        )]),
        tokens: Vec::new(),
        // Populated, not `None`: a key behind `skip_serializing_if` that
        // is never emitted cannot be compared against the TypeScript
        // mirror (see `wire_types.rs` → "Adding a DTO").
        table: Some(table_view()),
        children: Vec::new(),
    }
}

/// A table block's reading, built through `outl_md::tokenize_table` so
/// the fixture cannot disagree with what the backend actually emits.
pub fn table_view() -> outl_md::TableView {
    outl_md::tokenize_table("| Route | Pax |\n| --- | --: |\n| SP | 1203 |")
        .expect("the fixture is a table")
}

pub fn backlink_crumb() -> BacklinkCrumb {
    // Tokenized through the real tokenizer, so the fixture cannot
    // disagree with what a crumb actually carries: the whole point of
    // the field is that a client has no tokenizer to fall back on.
    let text = "week 34 — [[infra]]";
    BacklinkCrumb {
        id: "01JQ0000000000000000000002".into(),
        text: text.into(),
        tokens: outl_md::tokenize_owned(text),
    }
}

pub fn backlink() -> Backlink {
    Backlink {
        block_id: "01JQ0000000000000000000003".into(),
        block_text: "see [[infra]]".into(),
        todo: Some(TodoState::Done),
        source_page: Some(page_meta()),
        source_block: outline_node(),
        source_block_path: vec![0, 2],
        ancestors: vec![backlink_crumb()],
        source_path: Some("/w/pages/journal.md".into()),
    }
}

pub fn parse_warning() -> ParseWarning {
    ParseWarning {
        line: 3,
        raw: "# a heading".into(),
        kind: ParseWarningKind::UnrecognizedBlockMarker,
    }
}

pub fn md_ahead_of_log() -> MdAheadOfLog {
    MdAheadOfLog {
        path: "/w/pages/infra.md".into(),
        lines: 12,
        sample: "\"restarted the ingest worker\"".into(),
    }
}

pub fn page_view() -> PageView {
    PageView {
        page: page_meta(),
        outline: vec![outline_node()],
        backlinks: vec![backlink()],
        backlinks_order: outl_config::BacklinksOrder::Newest,
        // `Some` on purpose, like `dropped_edit` below: both
        // `skip_serializing_if`, so a `None` would drop the key.
        section_folds: Some(outl_actions::SectionFolds::default()),
        saved_backlinks_filter: Some(outl_actions::BacklinkFilter {
            clauses: vec![outl_actions::BacklinkFilterClause {
                facet: outl_actions::BacklinkFilterFacet::text("deploy").expect("a text facet"),
                exclude: false,
            }],
        }),
        page_properties: vec![("icon".into(), "🛠".into())],
        page_property_tokens: outl_actions::property_value::property_tokens(&[(
            "authors".into(),
            "[[Ana]]".into(),
        )]),
        warnings: vec![parse_warning()],
        md_ahead_of_log: Some(md_ahead_of_log()),
        md_ahead_of_log_checked: true,
        projection_error: Some("disk full".into()),
        // `Some` on purpose, like the two above: the field
        // `skip_serializing_if`s, so a `None` here would drop the key and
        // the pin would compare the interface against a reply that never
        // mentions it.
        dropped_edit: Some(dropped_edit()),
    }
}

/// The `kept_as` arm, because it is the one with every key present —
/// `DroppedEdit::lost` omits it by design.
pub fn dropped_edit() -> DroppedEdit {
    DroppedEdit::kept("01JQ0000000000000000000002", "01JQ0000000000000000000009")
}
