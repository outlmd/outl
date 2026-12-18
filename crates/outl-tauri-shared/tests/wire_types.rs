//! The Tauri wire contract has two declarations. This makes them agree.
//!
//! `crates/outl-frontend-shared/src/api/types.ts` opens by stating the
//! rule this file enforces:
//!
//! > Every shape here mirrors a `serde`-serialized Rust type. Adding a
//! > field on the Rust side means extending the interface here in the
//! > same change — backend and frontend share the wire format, never a
//! > generator.
//!
//! That decision stands; nothing here generates anything. What was
//! missing is the part that makes a hand-written mirror safe: something
//! that **fails** when the two halves stop matching. Until now, adding a
//! field to a Rust DTO and forgetting `types.ts` compiled cleanly in
//! both languages and surfaced as `undefined` at runtime, on a device,
//! in whichever client happened to read it first.
//!
//! This is the same shape as `outl-theme`'s `the_theme_tokens_match_the_palette`
//! (root `CLAUDE.md` invariant 13), one layer up: that test pins the CSS
//! token names against `Palette`'s fields, this one pins the TypeScript
//! interfaces against the JSON the backend actually emits. That test
//! caught a real bug on its first run, which is the argument for this
//! one.
//!
//! **The Rust side is the serialized value, not the struct definition.**
//! Every case below builds a real instance and runs it through
//! `serde_json`, so `#[serde(rename)]`, `rename_all`, `flatten` and
//! `skip_serializing_if` are all accounted for by construction rather
//! than by a parser guessing at attributes.
//!
//! **The struct literals are exhaustive on purpose.** Adding a field to
//! a Rust DTO breaks *this file's* compilation, which is the point: the
//! author is standing in the one place that also names the TypeScript
//! interface they have to update.
//!
//! ## Adding a DTO
//!
//! Build a value with every optional field populated (a `None` behind
//! `skip_serializing_if` emits no key, and a key that is never emitted
//! cannot be compared), then call `wire_pin::assert_wire_shape`.
//!
//! ## The other two halves
//!
//! A struct's key set is one third of the contract. `wire_enums.rs`
//! pins the variant sets `wire_keys` cannot even look at (it panics on
//! anything that is not a JSON object, and a `serde` enum is a string);
//! `wire_mirrors.rs` pins the shapes whose TypeScript lives outside
//! `types.ts`, which this file's coverage gate could not see until it
//! learned to walk `ts_parser::MIRROR_FILES`.

mod ts_parser;
mod wire_pin;

mod wire_fixtures;

use outl_tauri_shared::capture_inbox::CaptureDrainDto;
use outl_tauri_shared::commands::exec::{EmbedContent, PageEmbedContent, RunCodeBlockReply};
use outl_tauri_shared::commands::journal_stream::StreamDayReply;
use outl_tauri_shared::commands::link_append::LinkAppendLanded;
use outl_tauri_shared::commands::peers::{PeerDto, PeerStatusDto};
use outl_tauri_shared::commands::property::PropertyKey;
use outl_tauri_shared::commands::reminders::{
    RemindFieldsDto, ReminderDto, ReminderSettingsDto, SnoozePresetDto,
};
use outl_tauri_shared::commands::theme::ThemeConfigDto;
use outl_tauri_shared::commands::timeline::{PageTimelineDto, TimelineEventDto};
use outl_tauri_shared::commands::trash::{RestoreTrashReply, TrashEntryDto};
use outl_tauri_shared::commands::trust::{ActorActivityDto, DeviceActivityDto, ExportReportDto};
use outl_tauri_shared::merges::MergedEditDto;
use outl_tauri_shared::state::{
    BacklinksReply, CreateBlockReply, CutBlockReply, PasteReply, ProjectionWriteFailed,
    TemplateDto, WorkspaceSummary,
};

use wire_fixtures::{
    backlink, backlink_crumb, dropped_edit, md_ahead_of_log, namespace_child, outline_node,
    page_meta, page_view, parse_warning, table_view,
};
use wire_pin::assert_wire_shape;

// --- the pins ------------------------------------------------------------

#[test]
fn page_meta_matches_its_interface() {
    assert_wire_shape(&page_meta(), "PageMeta", &[]);
}

/// The Rust `OutlineNode` is the TypeScript `BlockNode`. The names differ by
/// history, not by shape.
#[test]
fn outline_node_matches_block_node() {
    assert_wire_shape(&outline_node(), "BlockNode", &[]);
}

/// A block whose text is a table carries the backend's reading of it.
/// Without this pin the field is `undefined` on the client and every
/// table falls silently back to a wall of pipes.
#[test]
fn table_view_matches_its_interface() {
    assert_wire_shape(&table_view(), "TableView", &[]);
}

#[test]
fn backlink_crumb_matches_its_interface() {
    assert_wire_shape(&backlink_crumb(), "BacklinkCrumb", &[]);
}

#[test]
fn backlink_matches_its_interface() {
    // `block_text` is the one declared asymmetry: the CLI / MCP JSON
    // envelope consumes it (`outl page rename` returns it inside
    // `affected_refs`), the GUI clients render `source_block.tokens`
    // instead. Documented on the Rust field; pinned here so removing it
    // from `types.ts` cannot look like an accident.
    assert_wire_shape(&backlink(), "Backlink", &["block_text"]);
}

#[test]
fn parse_warning_matches_its_interface() {
    assert_wire_shape(&parse_warning(), "ParseWarning", &[]);
}

#[test]
fn page_view_matches_its_interface() {
    assert_wire_shape(&page_view(), "PageView", &[]);
}

/// `view` is `Some` on purpose: a `None` serializes as `null` but the key
/// is still emitted, and the fixture is also what the TS side parses.
#[test]
fn stream_day_reply_matches_its_interface() {
    let dto = StreamDayReply {
        slug: "2026-12-01".into(),
        view: Some(page_view()),
        hidden_rows: 2800,
    };
    assert_wire_shape(&dto, "StreamDayReply", &[]);
}

/// The same value as a JSON file, for the TypeScript side to parse. A
/// fixture that is only hand-written is a third declaration of the
/// shape; this one is regenerated with `OUTL_UPDATE_WIRE_FIXTURES=1`.
#[test]
fn journal_stream_days_fixture_is_what_the_backend_emits() {
    let reply = vec![
        StreamDayReply {
            slug: "2026-12-01".into(),
            view: Some(page_view()),
            hidden_rows: 2800,
        },
        StreamDayReply {
            slug: "2026-11-30".into(),
            view: None,
            hidden_rows: 0,
        },
    ];
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/wire_fixtures/journal_stream_days.json");
    let emitted = serde_json::to_string_pretty(&reply).expect("serializes") + "\n";
    if std::env::var_os("OUTL_UPDATE_WIRE_FIXTURES").is_some() {
        std::fs::write(&path, &emitted).expect("write fixture");
    }
    let on_disk = std::fs::read_to_string(&path).expect("fixture exists");
    assert_eq!(
        on_disk, emitted,
        "tests/wire_fixtures/journal_stream_days.json is stale; \
         regenerate with OUTL_UPDATE_WIRE_FIXTURES=1"
    );
}

#[test]
fn md_ahead_of_log_matches_its_interface() {
    assert_wire_shape(&md_ahead_of_log(), "MdAheadOfLog", &[]);
}

/// The `kept_as` arm, which carries every key. `DroppedEdit::lost` omits
/// it (`skip_serializing_if`), so pinning that one instead would compare
/// the interface against a reply that never mentions the field the client
/// reads to select the new block.
#[test]
fn dropped_edit_matches_its_interface() {
    assert_wire_shape(&dropped_edit(), "DroppedEdit", &[]);
}

#[test]
fn projection_write_failed_matches_its_interface() {
    let dto = ProjectionWriteFailed {
        page_id: "01JQ0000000000000000000000".into(),
        md_ahead_of_log: Some(md_ahead_of_log()),
        error: "refused: page markdown ahead of log".into(),
    };
    assert_wire_shape(&dto, "ProjectionWriteFailed", &[]);
}

#[test]
fn create_block_reply_matches_its_interface() {
    let dto = CreateBlockReply {
        view: page_view(),
        new_id: "01JQ0000000000000000000004".into(),
    };
    assert_wire_shape(&dto, "CreateBlockReply", &[]);
}

#[test]
fn paste_reply_matches_its_interface() {
    // Every optional is `Some` on purpose: they `skip_serializing_if`,
    // so a `None` value would drop the keys and the pin would compare an
    // interface against a reply that never mentions the fields the
    // clients read.
    let dto = PasteReply {
        view: page_view(),
        host_text: Some("host text after the paste".into()),
        host_caret: Some(25),
        new_id: Some("01JQ0000000000000000000006".into()),
    };
    assert_wire_shape(&dto, "PasteReply", &[]);
}

#[test]
fn cut_block_reply_matches_its_interface() {
    let dto = CutBlockReply {
        markdown: "- cut me\n".into(),
        view: page_view(),
    };
    assert_wire_shape(&dto, "CutBlockReply", &[]);
}

#[test]
fn workspace_summary_matches_its_interface() {
    let dto = WorkspaceSummary {
        blocks: 66_000,
        ops: 120_000,
        actor: "01JQ0000000000000000000005".into(),
        storage_root: "/w".into(),
        ready: true,
        week_start: Some(outl_config::WeekStart::Monday),
        journal_title_format: Some("MMM do, yyyy".into()),
    };
    assert_wire_shape(&dto, "WorkspaceSummary", &[]);
}

/// `Palette` is the widest hand-mirrored shape in the contract (~45
/// fields) and the one invariant 13 already cares about. The CSS-token
/// test in `outl-theme` pins the token *names* against the struct; this
/// pins the TypeScript interface against the JSON, closing the third
/// side of the same triangle.
#[test]
fn palette_matches_its_interface() {
    assert_wire_shape(&outl_theme::default(), "Palette", &[]);
}

// --- the rest of the wire ------------------------------------------------

#[test]
fn peer_dto_matches_its_interface() {
    let dto = PeerDto {
        node_id: "abc123".into(),
        alias: Some("laptop".into()),
        added_at: "2026-09-09T09:00:00Z".into(),
    };
    assert_wire_shape(&dto, "PeerDto", &[]);
}

#[test]
fn peer_status_dto_matches_its_interface() {
    let dto = PeerStatusDto {
        node_id: "abc123".into(),
        alias: Some("phone".into()),
        online: true,
        rtt_ms: Some(42),
        pending_ops: Some(3),
    };
    assert_wire_shape(&dto, "PeerStatusDto", &[]);
}

#[test]
fn property_key_matches_its_interface() {
    let dto = PropertyKey {
        key: "owner".into(),
        uses: 12,
    };
    assert_wire_shape(&dto, "PropertyKey", &[]);
}

#[test]
fn theme_config_matches_its_interface() {
    let dto = ThemeConfigDto {
        preset: "outl".into(),
        preset_dark: "outl".into(),
        mode: "system".into(),
    };
    assert_wire_shape(&dto, "ThemeConfig", &[]);
}

#[test]
fn snooze_preset_matches_its_interface() {
    let dto = SnoozePresetDto {
        id: "1h".into(),
        label: "Snooze 1h".into(),
    };
    assert_wire_shape(&dto, "SnoozePreset", &[]);
}

#[test]
fn reminder_settings_matches_its_interface() {
    let dto = ReminderSettingsDto {
        enabled: true,
        quiet_hours: "22:00-07:00".into(),
    };
    assert_wire_shape(&dto, "ReminderSettings", &[]);
}

#[test]
fn reminder_matches_its_interface() {
    let dto = ReminderDto {
        block_id: "01JQ0000000000000000000001".into(),
        page_slug: "2026-09-09".into(),
        page_title: "September 9th, 2026".into(),
        text: "TODO call the bank".into(),
        plain_text: "call the bank".into(),
        rule: "10am".into(),
        anchor_date: "2026-09-09".into(),
        done: false,
        next_fire: Some("2026-09-09T10:00:00".into()),
        snoozed_until: Some("2026-09-09T11:00:00".into()),
        urgency: outl_actions::reminders::Urgency::Soon,
    };
    // `plain_text` is the second declared asymmetry, and this pin found
    // it on its first run: the backend emits it and no frontend reads
    // it, because the only consumer is the OS notification body, built
    // in Rust (`deliver_due_reminders` on both clients). The panel
    // renders `text`.
    //
    // The reason lives here and not as a comment in `types.ts` on
    // purpose — one owner, and this is the thing that fails if someone
    // adds the field on either side.
    assert_wire_shape(&dto, "Reminder", &["plain_text"]);
}

#[test]
fn remind_fields_match_their_interface() {
    // The `date` arm, because it is the one carrying a field the other
    // two leave `None` — a pin built on `done` would pass with
    // `until_date` missing from either side.
    let dto = RemindFieldsDto {
        anchor: "at".into(),
        hour: 15,
        minute: 30,
        every_minutes: Some(60),
        until: "date".into(),
        until_hour: None,
        until_minute: None,
        until_date: Some("2026-12-20".into()),
        max_fires: Some(5),
    };
    assert_wire_shape(&dto, "RemindFields", &[]);
}

#[test]
fn template_dto_matches_its_interface() {
    let dto = TemplateDto {
        name: "standup".into(),
        slug: "templates/standup".into(),
        duplicate: true,
    };
    assert_wire_shape(&dto, "TemplateDto", &[]);
}

#[test]
fn exec_output_matches_its_interface() {
    let dto = outl_actions::ExecOutputDto {
        stdout: "42\n".into(),
        stderr: String::new(),
        duration_ms: 7,
        exit: "Ok".into(),
    };
    assert_wire_shape(&dto, "ExecOutputDto", &[]);
}

#[test]
fn run_code_block_reply_matches_its_interface() {
    let dto = RunCodeBlockReply {
        language: "python".into(),
        result_ok: Some(outl_actions::ExecOutputDto {
            stdout: "42\n".into(),
            stderr: String::new(),
            duration_ms: 7,
            exit: "Ok".into(),
        }),
        error: Some("boom".into()),
        view: page_view(),
    };
    assert_wire_shape(&dto, "RunCodeBlockReply", &[]);
}

/// The Rust `EmbedContent` is the TypeScript `ResolvedBlock` — one
/// command (`resolve_embeds`) serves both `((ref))` and `!((embed))`.
#[test]
fn embed_content_matches_resolved_block() {
    let dto = EmbedContent {
        handle: "blk-abc123".into(),
        text: "the source block".into(),
        page_slug: "infra".into(),
        block_id: "01J0000000000000000000000A".into(),
        status: Some("TODO".into()),
        children: vec![outline_node()],
    };
    assert_wire_shape(&dto, "ResolvedBlock", &[]);
}

/// The `![[page]]` reply (issue #190). Keyed by the name as written, so
/// the DTO itself carries the slug it resolved to — and a key missing
/// here is an embed that renders nothing on a device, in both clients.
#[test]
fn page_embed_content_matches_its_interface() {
    let dto = PageEmbedContent {
        slug: "infra".into(),
        title: "Infra".into(),
        blocks: vec![outline_node()],
    };
    assert_wire_shape(&dto, "PageEmbedContent", &[]);
}

#[test]
fn timeline_event_matches_its_interface() {
    let dto = TimelineEventDto {
        at_ms: 1_757_000_000_000,
        actor: "01JQ0000000000000000000005".into(),
        block: "01JQ0000000000000000000001".into(),
        block_deleted: false,
        change: "edited".into(),
        from: Some("before".into()),
        to: Some("after".into()),
        text: Some("trashed text".into()),
        key: Some("owner".into()),
    };
    assert_wire_shape(&dto, "TimelineEvent", &[]);
}

#[test]
fn page_timeline_matches_its_interface() {
    let dto = PageTimelineDto {
        slug: "infra".into(),
        total: 120,
        truncated: true,
        events: Vec::new(),
    };
    assert_wire_shape(&dto, "PageTimeline", &[]);
}

/// A trash row's key set.
///
/// `refusal` is on the wire as `null` when a restore would work, never
/// absent: a client switches on it to decide whether the row is
/// actionable, and `skip_serializing_if` would make "restorable" and
/// "field I forgot to read" the same shape.
#[test]
fn trash_entry_matches_its_interface() {
    let dto = TrashEntryDto {
        id: "01JQ0000000000000000000001".into(),
        text: "o bloco apagado".into(),
        page: Some("arquivo".into()),
        blocks: 3,
        deleted_at_ms: Some(1_757_000_000_000),
        refusal: Some("cannot restore a page".into()),
    };
    assert_wire_shape(&dto, "TrashEntry", &[]);
}

#[test]
fn restore_trash_reply_matches_its_interface() {
    let dto = RestoreTrashReply {
        id: "01JQ0000000000000000000001".into(),
        blocks: 1,
        view: None,
    };
    assert_wire_shape(&dto, "RestoreTrashResult", &[]);
}

#[test]
fn link_append_landed_matches_its_interface() {
    let dto = LinkAppendLanded {
        view: page_view(),
        block_id: "01JQ0000000000000000000001".into(),
    };
    assert_wire_shape(&dto, "LinkAppendLanded", &[]);
}

#[test]
fn actor_activity_matches_its_interface() {
    let dto = ActorActivityDto {
        actor: "01JQ0000000000000000000005".into(),
        ops: 12,
        last_at_ms: 1_757_000_000_000,
        is_local: true,
    };
    assert_wire_shape(&dto, "ActorActivity", &[]);
}

#[test]
fn device_activity_matches_its_interface() {
    let dto = DeviceActivityDto {
        actors: Vec::new(),
        complete: true,
    };
    assert_wire_shape(&dto, "DeviceActivity", &[]);
}

#[test]
fn export_report_matches_its_interface() {
    let dto = ExportReportDto {
        dir: "/tmp/outl-export-x".into(),
        pages: 3,
        assets: 1,
    };
    assert_wire_shape(&dto, "ExportReport", &[]);
}

#[test]
fn backlinks_reply_matches_page_backlinks() {
    let dto = BacklinksReply {
        backlinks: vec![backlink()],
        backlinks_order: outl_config::BacklinksOrder::Oldest,
        backlinks_filter: outl_actions::BacklinkFilter {
            clauses: vec![
                outl_actions::BacklinkFilterClause {
                    facet: outl_actions::BacklinkFilterFacet::page(
                        "ops",
                        "Ops",
                        Some("01JQ0000000000000000000005".into()),
                    )
                    .expect("a page facet"),
                    exclude: false,
                },
                outl_actions::BacklinkFilterClause {
                    facet: outl_actions::BacklinkFilterFacet::text("deploy prod")
                        .expect("a text facet"),
                    exclude: true,
                },
            ],
        },
        saved_backlinks_filter: outl_actions::BacklinkFilter {
            clauses: vec![outl_actions::BacklinkFilterClause {
                facet: outl_actions::BacklinkFilterFacet::text("deploy").expect("a text facet"),
                exclude: false,
            }],
        },
        backlinks_total: 312,
        namespace_backlinks: vec![backlink()],
        namespace_backlinks_total: 3221,
        namespace_children: vec![namespace_child()],
    };
    assert_wire_shape(&dto, "PageBacklinks", &[]);
}

/// The synced section folds (RFC 0683). Three bools, so a renamed field is
/// the only thing that can drift; the defaults are pinned in
/// `wire_mirrors.rs`.
#[test]
fn section_folds_matches_its_interface() {
    assert_wire_shape(&outl_actions::SectionFolds::default(), "SectionFolds", &[]);
}

/// One nested-page row inside a backlinks reply (issue #275).
#[test]
fn namespace_child_matches_its_interface() {
    assert_wire_shape(&namespace_child(), "NamespaceChild", &[]);
}

#[test]
fn merged_edit_matches_its_interface() {
    let dto = MergedEditDto {
        id: "m1".into(),
        page_id: "p".into(),
        page_title: "Inbox".into(),
        block_id: "b".into(),
        ours: "buy milk".into(),
        merged: "buy oat milk".into(),
        peer_actor: "01JQ0000000000000000000005".into(),
        at_ms: 1_757_000_000_000,
    };
    assert_wire_shape(&dto, "MergedEdit", &[]);
}

#[test]
fn capture_drain_matches_its_interface() {
    let dto = CaptureDrainDto {
        landed: 2,
        skipped: 0,
        page_ids: vec!["01JQ0000000000000000000005".into()],
    };
    assert_wire_shape(&dto, "CaptureDrain", &[]);
}
