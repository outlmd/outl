//! Wire shapes whose TypeScript mirror does **not** live in
//! `@outl/shared/api/types.ts`.
//!
//! The coverage gate used to walk exactly one file. That made it
//! accurate about a universe it had chosen, and silent about everything
//! outside it: fourteen hand-written mirrors lived in
//! `@outl/shared/api/commands.ts`, `outl-desktop/src/lib/api.ts` and
//! `outl-desktop/src/lib/events.ts`, and not one of them was pinned,
//! exempted, or counted. A gate that overstates its own reach is worse
//! than no gate, because the number it prints is what stops anyone
//! looking.
//!
//! Nothing about these shapes made them unpinnable — the reader simply
//! never opened the files. `ts_parser::MIRROR_FILES` is the fix, and
//! this file is what that widening exposed.
//!
//! Two of them stay out of reach and say so in [`FOREIGN_CRATE_GAPS`]:
//! their Rust type lives in `outl-desktop`, which this crate does not
//! (and should not) depend on.

mod ts_parser;
mod wire_fixtures;
mod wire_pin;

use std::collections::BTreeSet;

use outl_shortcuts::{Chord, ChordSequence, Key, Modifiers, Support};
use outl_tauri_shared::commands::insert::list_insert_commands;
use outl_tauri_shared::commands::page_merge::{
    MergePagesReply, MergePagesReport, PropertyConflictView, RenamePageReport,
};
use outl_tauri_shared::commands::shortcuts::SupportDto;
use outl_tauri_shared::commands::tasks::{OpenTasks, TaskChild, TaskHit};
use outl_tauri_shared::commands::unlinked_references::PageUnlinkedReferences;
use outl_tauri_shared::plugin_dto::PluginKeybindingDto;
use outl_tauri_shared::state::{BlockHit, RefProjectionFailed};
use outl_tauri_shared::WorkspaceOpenFailure;

use wire_fixtures::{backlink, page_view};
use wire_pin::assert_wire_shape;

// --- @outl/shared/api/commands.ts -----------------------------------------

#[test]
fn emoji_hit_matches_its_interface() {
    let dto = outl_md::EmojiHit {
        shortcode: "tada".into(),
        glyph: "🎉".into(),
        score: 90,
    };
    assert_wire_shape(&dto, "EmojiHit", &[]);
}

#[test]
fn block_hit_matches_its_interface() {
    let dto = BlockHit {
        handle: "blk-r6s4a1".into(),
        id: "01J0000000000000000000000".into(),
        text: "restarted the ingest worker".into(),
        source_slug: "infra".into(),
    };
    assert_wire_shape(&dto, "BlockHit", &[]);
}

#[test]
fn imported_asset_matches_its_interface() {
    let dto = outl_actions::ImportedAsset {
        rel_path: "assets/abc123.pdf".into(),
        display_name: "invoice.pdf".into(),
        is_image: false,
        markdown: "[invoice.pdf](assets/abc123.pdf)".into(),
    };
    assert_wire_shape(&dto, "ImportedAsset", &[]);
}

// --- @outl/shared/boot/failure.ts -----------------------------------------

#[test]
fn workspace_open_failure_matches_its_interface() {
    let dto = WorkspaceOpenFailure {
        path: "C:\\Users\\a\\outl".into(),
        reason: "the folder no longer exists".into(),
    };
    assert_wire_shape(&dto, "WorkspaceOpenFailure", &[]);
}

// --- @outl/shared/api/overview.ts ----------------------------------------

#[test]
fn open_tasks_match_their_interfaces() {
    let child = TaskChild {
        id: "01J0000000000000000000001".into(),
        status: Some("todo".into()),
        text: "find the number".into(),
    };
    let hit = TaskHit {
        id: "01J0000000000000000000000".into(),
        source_slug: "2026-10-12".into(),
        status: "todo".into(),
        text: "call the bank".into(),
        children: vec![child.clone()],
        children_total: 2,
        subtasks_total: 1,
        subtasks_done: 0,
    };
    assert_wire_shape(&child, "TaskChild", &[]);
    assert_wire_shape(&hit, "TaskHit", &[]);
    let dto = OpenTasks {
        total: 1,
        tasks: vec![hit],
    };
    assert_wire_shape(&dto, "OpenTasks", &[]);
}

// --- @outl/shared/api/graph.ts --------------------------------------------

/// The three graph shapes. Struct literals on purpose: a field added in
/// Rust stops this compiling until someone looks at the interface.
#[test]
fn page_graph_matches_its_interfaces() {
    let dto = outl_actions::PageGraph {
        nodes: vec![
            outl_actions::GraphNode {
                slug: "infra".into(),
                title: "Infra".into(),
                kind: outl_actions::PageKind::Page,
                tag: false,
                degree: 1,
            },
            outl_actions::GraphNode {
                slug: "2026-10-12".into(),
                title: "October 12th, 2026".into(),
                kind: outl_actions::PageKind::Journal,
                tag: false,
                degree: 1,
            },
        ],
        edges: vec![outl_actions::GraphEdge {
            source: 1,
            target: 0,
            weight: 2,
            tag_only: false,
        }],
    };
    assert_wire_shape(&dto.nodes[0], "GraphNode", &[]);
    assert_wire_shape(&dto.edges[0], "GraphEdge", &[]);
    assert_wire_shape(&dto, "PageGraph", &[]);
}

// --- @outl/shared/api/backlinks.ts (the filter) -----------------------------
//
// `BacklinkFilterFacet` is a tagged union and is pinned in `wire_enums.rs`;
// what is left here is the structs around it.

fn page_clause() -> outl_actions::BacklinkFilterClause {
    outl_actions::BacklinkFilterClause {
        facet: outl_actions::BacklinkFilterFacet::page(
            "ops",
            "Ops",
            Some("01JQ0000000000000000000005".into()),
        )
        .expect("a page facet"),
        exclude: true,
    }
}

#[test]
fn backlink_filter_matches_its_interface() {
    let dto = outl_actions::BacklinkFilter {
        clauses: vec![page_clause()],
    };
    assert_wire_shape(&dto, "BacklinkFilter", &[]);
}

#[test]
fn backlink_filter_clause_matches_its_interface() {
    assert_wire_shape(&page_clause(), "BacklinkFilterClause", &[]);
}

#[test]
fn backlink_facet_matches_its_interface() {
    let dto = outl_actions::BacklinkFacet {
        slug: "2026-11-20".into(),
        page_id: Some("01JQ0000000000000000000005".into()),
        label: "November 20th, 2026".into(),
        is_journal: true,
        count: 41,
    };
    assert_wire_shape(&dto, "BacklinkFacet", &[]);
}

// --- @outl/shared/api/page-merge.ts ----------------------------------------
//
// `RenamePageReply` is a tagged union and is pinned in `wire_enums.rs`;
// what is left here is the structs it and `MergePagesReply` carry.

#[test]
fn property_conflict_view_matches_its_interface() {
    let dto = PropertyConflictView {
        key: "status".into(),
        kept: "active".into(),
        dropped: "draft".into(),
    };
    assert_wire_shape(&dto, "PropertyConflictView", &[]);
}

#[test]
fn rename_page_report_matches_its_interface() {
    let dto = RenamePageReport {
        old_slug: "alpha".into(),
        old_title: "Alpha".into(),
        rewritten_blocks: 3,
        skipped_namespace_refs: 1,
    };
    assert_wire_shape(&dto, "RenamePageReport", &[]);
}

#[test]
fn merge_pages_report_matches_its_interface() {
    assert_wire_shape(&merge_report(), "MergePagesReport", &[]);
}

#[test]
fn merge_pages_reply_matches_its_interface() {
    let dto = MergePagesReply {
        view: page_view(),
        report: merge_report(),
    };
    assert_wire_shape(&dto, "MergePagesReply", &[]);
}

fn merge_report() -> MergePagesReport {
    MergePagesReport {
        source_slug: "draft".into(),
        source_title: "Draft".into(),
        target_slug: "main".into(),
        target_title: "Main".into(),
        moved_blocks: 2,
        rewritten_blocks: 1,
        skipped_namespace_refs: 0,
        property_conflicts: vec![PropertyConflictView {
            key: "status".into(),
            kept: "active".into(),
            dropped: "draft".into(),
        }],
        aliases_added: vec!["draft".into()],
        already_merged: false,
    }
}

// --- @outl/shared/api/commands-shortcuts.ts (the shortcut catalog) --------
//
// `Key` and `Action` are unions and are pinned in `wire_enums.rs`;
// what is left here is the three structs that carry them.

#[test]
fn chord_matches_its_interface() {
    let dto = Chord {
        mods: Modifiers(0b0101),
        key: Key::char('p'),
    };
    assert_wire_shape(&dto, "Chord", &[]);
}

/// `Binding.chord` is a `ChordSequence`, which is
/// `#[serde(transparent)]` over `Vec<Chord>` — so the wire carries an
/// array and the TypeScript says `Chord[]`. A two-chord sequence (the
/// vim-style `g j`) is the shape worth building here: a one-element
/// value would serialize identically whether or not the transparency
/// survived.
#[test]
fn binding_matches_its_interface() {
    let dto = outl_shortcuts::Binding::new(
        ChordSequence(vec![
            Chord {
                mods: Modifiers(0),
                key: Key::char('g'),
            },
            Chord {
                mods: Modifiers(0),
                key: Key::char('j'),
            },
        ]),
        outl_shortcuts::Mode::Normal,
        outl_shortcuts::Action::NextDay,
        "Next day",
    );
    assert_wire_shape(&dto, "Binding", &[]);
}

/// `InsertCommandDto`'s fields are private, so the pin takes a row out
/// of the command body — the value a client actually receives. The
/// catalog is never empty, which `outl_actions::insert`'s own tests
/// pin from the other side.
#[test]
fn insert_command_matches_its_interface() {
    let rows = list_insert_commands();
    let row = rows.first().expect("the insert catalog is never empty");
    assert_wire_shape(row, "InsertCommandDto", &[]);
}

/// The lesser `Support` states carry the sentence shown to the user
/// (root `CLAUDE.md` invariant 12), so the example must be one of them:
/// `Full` serializes `why` as `null`, which is still a key, but a value
/// that exercises the string is the honest one to pin.
#[test]
fn support_dto_matches_its_interface() {
    let dto = SupportDto::from(Support::Partial("only the block, not the character"));
    assert_wire_shape(&dto, "SupportDto", &[]);
}

/// The Rust `ActionSupportDto` is the TypeScript `ActionSupport`. Its
/// fields are private, so the pin takes a row straight out of the
/// command body — which is the value a client actually receives.
#[test]
fn action_support_matches_its_interface() {
    let rows = outl_tauri_shared::commands::shortcuts::list_action_support();
    let row = rows.first().expect("the action catalog is never empty");
    assert_wire_shape(row, "ActionSupport", &[]);
}

// --- outl-desktop/src/lib/api.ts (desktop-only: plugin chords) -----------

#[test]
fn plugin_keybinding_matches_its_interface() {
    let dto = PluginKeybindingDto {
        chord: ChordSequence(vec![Chord {
            mods: Modifiers(0b1000),
            key: Key::char('k'),
        }]),
        mode: outl_shortcuts::Mode::Global,
        plugin_id: "app.outl.demo".into(),
        command_id: "demo.run".into(),
        description: "Run the demo".into(),
    };
    assert_wire_shape(&dto, "PluginKeybinding", &[]);
}

// --- outl-desktop/src/lib/events.ts ---------------------------------------

/// This payload was a `serde_json::json!` literal until this change.
/// The JSON is the same; what is new is that there is now something to
/// serialize, which is the only reason the mirror can be pinned at all.
#[test]
fn ref_projection_failed_matches_its_interface() {
    let dto = RefProjectionFailed {
        target: "infra".into(),
        error: "disk full".into(),
    };
    assert_wire_shape(&dto, "RefProjectionFailedPayload", &[]);
}

// --- @outl/shared/api/unlinked-references.ts -------------------------------

fn unlinked_ref() -> outl_actions::UnlinkedRef {
    outl_actions::UnlinkedRef {
        backlink: backlink(),
        matched: "infra".into(),
    }
}

/// `block_text` is omitted for the reason `Backlink`'s pin gives.
#[test]
fn unlinked_ref_matches_its_interface() {
    assert_wire_shape(&unlinked_ref(), "UnlinkedRef", &["block_text"]);
}

#[test]
fn page_unlinked_references_matches_its_interface() {
    let dto = PageUnlinkedReferences {
        references: vec![unlinked_ref()],
        total: 1,
    };
    assert_wire_shape(&dto, "PageUnlinkedReferences", &[]);
}

// --- what stays out of reach ----------------------------------------------

/// Mirrors this crate cannot pin because their Rust type lives in a
/// client crate, keyed by TypeScript name.
///
/// The reason is a real boundary, not a shrug: `outl-tauri-shared` is a
/// *dependency* of both clients, so depending back on `outl-desktop`
/// would be a cycle. Closing either gap means moving the Rust type down
/// here, which is a design decision with its own cost — not something
/// to do for a test.
///
/// `wire_types.rs`'s coverage gate reads this table, so a row here is
/// counted as a declared gap rather than silently missing.
pub const FOREIGN_CRATE_GAPS: &[(&str, &str)] = &[
    (
        "Settings",
        "Rust `Settings` lives in outl-desktop/src-tauri/src/settings.rs; \
         outl-tauri-shared is that crate's dependency and cannot depend back",
    ),
    (
        "PeerPairingTicketPayload",
        "emitted by outl-desktop/src-tauri/src/commands/peers.rs, which is \
         downstream of this crate",
    ),
];

/// A gap that has been closed must not keep its excuse.
///
/// Invariant 10's "exemptions that outlived their premise" is not a
/// hypothetical here: every one of the eight `UNPINNED` rows this change
/// deleted claimed to need "a live PluginService", and all eight were
/// plain `pub` structs with `pub` fields.
#[test]
fn no_foreign_crate_gap_is_actually_reachable() {
    for (name, why) in FOREIGN_CRATE_GAPS {
        assert!(
            !why.trim().is_empty(),
            "the gap recorded for {name} has no reason"
        );
        assert!(
            why.contains("outl-desktop"),
            "{name}: this table is only for types owned by a client crate. \
             A type this crate can reach belongs in a pin, not here."
        );
    }
    let names: BTreeSet<&str> = FOREIGN_CRATE_GAPS.iter().map(|(n, _)| *n).collect();
    assert_eq!(
        names.len(),
        FOREIGN_CRATE_GAPS.len(),
        "a TypeScript name is listed twice"
    );
}

// --- @outl/shared/section-fold/pref.ts ---------------------------------------

/// The client shows `SECTION_FOLD_DEFAULTS` until the first open reply
/// hydrates it, so a drift from the owner flashes the wrong fold. Read the
/// literal out of the TypeScript source rather than retyping the table here:
/// a table retyped in a test is a second owner of the fact.
#[test]
fn section_fold_defaults_match_the_owner() {
    let src = ts_parser::mirror_source("../outl-frontend-shared/src/section-fold/pref.ts");
    let body = src
        .split("SECTION_FOLD_DEFAULTS")
        .nth(1)
        .and_then(|rest| rest.split('{').nth(1))
        .and_then(|rest| rest.split('}').next())
        .expect("SECTION_FOLD_DEFAULTS is an object literal");
    let read = |key: &str| -> bool {
        let line = body
            .lines()
            .find(|l| l.contains(key))
            .unwrap_or_else(|| panic!("no `{key}` in SECTION_FOLD_DEFAULTS"));
        line.contains("true")
    };
    let owner = outl_actions::SectionFolds::default();
    assert_eq!(read("backlinks:"), owner.backlinks);
    assert_eq!(read("\"nested-pages\""), owner.nested_pages);
    assert_eq!(read("\"namespace-mentions\""), owner.namespace_mentions);
}
