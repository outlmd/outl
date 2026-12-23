//! Unlinked references through the real commands: listing a plain-text
//! mention, linking it, every refusal, and which index the slot holds.
//! The matching and the rewrite are `outl_actions`'s and tested there.

mod view_host;

use outl_actions::{append_block, delete, edit_text};
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;
use outl_tauri_shared::commands::unlinked_references::{
    link_unlinked_reference, page_unlinked_references, PageUnlinkedReferences,
    UNLINKED_REFERENCE_CAP,
};
use outl_tauri_shared::state::PageView;
use tauri::async_runtime::block_on;
use tempfile::TempDir;
use view_host::*;

const MENTION: &str = "talk about target today";

/// The shared fixture plus one block on `notes` naming `target` in prose.
fn mentioning() -> (TempDir, TestHost) {
    host_with(|ws, hlc, notes| {
        append_block(ws, hlc, Some(notes), Some(MENTION)).expect("a mention");
    })
}

fn list(host: &TestHost) -> PageUnlinkedReferences {
    block_on(page_unlinked_references(host, "target".into())).expect("list")
}

fn link(host: &TestHost, block_id: &str) -> Result<PageView, String> {
    link_unlinked_reference(host, "target".into(), "notes".into(), block_id.into())
}

fn op_count(host: &TestHost) -> usize {
    host.workspace.lock().as_ref().expect("ws").log().len()
}

fn mutate(host: &TestHost, f: impl FnOnce(&mut Workspace, &HlcGenerator, NodeId), id: &str) {
    let node: NodeId = outl_tauri_shared::helpers::parse_node_id(id).expect("id");
    let mut guard = host.workspace.lock();
    f(guard.as_mut().expect("ws"), &host.hlc, node);
}

/// `None` while the slot is empty.
fn slot_has_unlinked(host: &TestHost) -> Option<bool> {
    host.backlinks.lock().as_ref().map(|i| i.has_unlinked())
}

fn assert_refused_without_an_op(host: &TestHost, block_id: &str) -> String {
    let before = op_count(host);
    let error = link(host, block_id).expect_err("refused");
    assert_eq!(op_count(host), before, "no op for: {error}");
    error
}

#[test]
fn a_plain_text_mention_is_listed() {
    let (_tmp, host) = mentioning();
    let reply = list(&host);
    assert_eq!(reply.total, 1);
    let row = &reply.references[0];
    assert_eq!(row.matched, "target");
    assert_eq!(row.backlink.source_block.text, MENTION);
    assert_eq!(
        row.backlink.source_page.as_ref().map(|p| p.slug.as_str()),
        Some("notes")
    );
}

#[test]
fn linking_moves_the_row_into_the_linked_references() {
    let (_tmp, host) = mentioning();
    let id = list(&host).references[0].backlink.block_id.clone();
    let before = op_count(&host);

    let view = link(&host, &id).expect("linked");

    assert_eq!(op_count(&host), before + 1, "one edit");
    assert_eq!(view.page.slug, "notes");
    assert_eq!(
        slot_has_unlinked(&host),
        Some(true),
        "the commit patched the slot instead of dropping it"
    );
    assert_eq!(list(&host).total, 0);
    let linked = get(&host, "target");
    let row = linked.backlinks.iter().find(|b| b.block_id == id);
    assert_eq!(
        row.expect("now linked").source_block.text,
        "talk about [[target]] today"
    );
}

#[test]
fn a_second_link_of_the_same_block_is_refused() {
    let (_tmp, host) = mentioning();
    let id = list(&host).references[0].backlink.block_id.clone();
    link(&host, &id).expect("linked");

    let error = assert_refused_without_an_op(&host, &id);
    assert_eq!(error, outl_actions::refusal::unlinked_mention_gone_text());
}

#[test]
fn an_edited_away_mention_is_refused() {
    let (_tmp, host) = mentioning();
    let id = list(&host).references[0].backlink.block_id.clone();
    mutate(
        &host,
        |ws, hlc, node| edit_text(ws, hlc, node, "nothing to see").expect("edit"),
        &id,
    );
    reproject(&host);

    let error = assert_refused_without_an_op(&host, &id);
    assert_eq!(error, outl_actions::refusal::unlinked_mention_gone_text());
}

#[test]
fn a_dead_block_is_refused() {
    let (_tmp, host) = mentioning();
    let id = list(&host).references[0].backlink.block_id.clone();
    mutate(
        &host,
        |ws, hlc, node| delete(ws, hlc, node).expect("delete"),
        &id,
    );

    assert_refused_without_an_op(&host, &id);
}

#[test]
fn a_page_ahead_of_the_log_is_refused_and_left_alone() {
    let (_tmp, host) = mentioning();
    let id = list(&host).references[0].backlink.block_id.clone();
    let path = host.root.join("pages/notes.md");
    let mut md = std::fs::read_to_string(&path).expect("notes.md");
    md.push_str("- a line no op holds\n");
    std::fs::write(&path, &md).expect("write");
    // outl wrote these bytes last as far as the sidecar knows, and no op
    // holds the new line: the state the guard exists for.
    let sidecar_path = outl_md::sidecar::sidecar_path_for(&path);
    let mut sidecar = outl_md::sidecar::read(&sidecar_path).expect("sidecar");
    sidecar.last_synced_hash = outl_md::sidecar::file_hash(&md);
    outl_md::sidecar::write(&sidecar_path, &sidecar).expect("restamp");

    let error = assert_refused_without_an_op(&host, &id);
    assert_ne!(error, outl_actions::refusal::unlinked_mention_gone_text());
    assert_eq!(std::fs::read_to_string(&path).expect("notes.md"), md);
}

#[test]
fn only_the_unlinked_list_builds_the_unlinked_half() {
    let (_tmp, host) = mentioning();
    get(&host, "target");
    assert_eq!(slot_has_unlinked(&host), Some(false));

    list(&host);
    assert_eq!(slot_has_unlinked(&host), Some(true), "upgraded on demand");

    get(&host, "target");
    assert_eq!(slot_has_unlinked(&host), Some(true), "and kept");
}

#[test]
fn a_long_list_is_capped_and_keeps_the_real_total() {
    let (_tmp, host) = host_with(|ws, hlc, notes| {
        for i in 0..UNLINKED_REFERENCE_CAP + 5 {
            append_block(ws, hlc, Some(notes), Some(&format!("target number {i}")))
                .expect("a mention");
        }
    });
    let reply = list(&host);
    assert_eq!(reply.references.len(), UNLINKED_REFERENCE_CAP);
    assert_eq!(reply.total, UNLINKED_REFERENCE_CAP + 5);
}
