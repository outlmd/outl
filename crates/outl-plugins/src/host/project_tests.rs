//! `build_projection`: the memoized page lookup must answer exactly what the
//! per-block climb did, and a big workspace must stay cheap to project.

use std::time::Instant;

use outl_actions::block;
use outl_actions::page::{self, PageKind};
use outl_core::fractional::Fractional;
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::op::{LogOp, Op};
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;

use super::project::{build_read_model, page_slug_of};
use crate::host::tests::ws;

/// What the projection did before the memo: `page_meta` on the parent and on
/// every ancestor, per block.
fn top_level_by_page_meta(workspace: &Workspace, parent: NodeId) -> bool {
    parent == NodeId::root()
        || parent == NodeId::trash()
        || page::page_meta(workspace, parent).is_some()
}

#[test]
fn the_memoized_page_lookup_agrees_with_the_plain_climb_for_every_block() {
    let (mut ws, hlc) = ws();
    for slug in ["alpha", "beta"] {
        let p = page::open_or_create(&mut ws, &hlc, slug, slug, PageKind::Page).unwrap();
        let top = block::create_under(&mut ws, &hlc, p, Some("top")).unwrap();
        let mid = block::create_under(&mut ws, &hlc, top, Some("mid")).unwrap();
        block::create_under(&mut ws, &hlc, mid, Some("deep")).unwrap();
        block::create_under(&mut ws, &hlc, p, Some("second top")).unwrap();
    }
    // A subtree in the trash: still projected, with no page.
    let alpha = page::find_by_slug(&ws, "alpha").unwrap();
    let doomed = block::create_under(&mut ws, &hlc, alpha, Some("doomed")).unwrap();
    block::create_under(&mut ws, &hlc, doomed, Some("doomed child")).unwrap();
    block::delete(&mut ws, &hlc, doomed).unwrap();

    let model = build_read_model(&ws);
    assert!(model.blocks.len() >= 10, "got {}", model.blocks.len());
    for b in &model.blocks {
        let id = NodeId(b.id.parse::<ulid::Ulid>().unwrap());
        let parent = ws.tree().parent(id).unwrap();
        assert_eq!(
            b.page,
            page_slug_of(&ws, id).unwrap_or_default(),
            "page of {}",
            b.text
        );
        let want = (!top_level_by_page_meta(&ws, parent)).then(|| parent.to_string());
        assert_eq!(b.parent, want, "parent of {}", b.text);
    }
    assert!(
        model
            .blocks
            .iter()
            .any(|b| b.text == "doomed child" && b.page.is_empty()),
        "trashed blocks keep projecting with no page"
    );
}

fn op(g: &HlcGenerator, op: Op) -> LogOp {
    let ts = g.next();
    LogOp {
        ts,
        actor: ts.actor,
        op,
    }
}

/// `pages` pages of `blocks` blocks each (chains three deep), built straight
/// from ops: the actions look siblings up per call and would make the setup
/// the slow part.
fn big_workspace(pages: usize, blocks: usize) -> Workspace {
    let actor = ActorId::new();
    let g = HlcGenerator::new(actor);
    let mut ws = Workspace::open_in_memory(actor).unwrap();
    for p in 0..pages {
        let page = NodeId::new();
        ws.apply(op(
            &g,
            Op::Create {
                node: page,
                parent: NodeId::root(),
                position: Fractional::first(),
            },
        ))
        .unwrap();
        for (key, value) in [
            (page::SLUG_KEY, format!("page-{p}")),
            ("page-kind", "page".into()),
        ] {
            ws.apply(op(
                &g,
                Op::SetProp {
                    node: page,
                    key: key.into(),
                    value: Some(PropValue::Text(value)),
                    old_value: None,
                },
            ))
            .unwrap();
        }
        let mut prev = page;
        for i in 0..blocks {
            let node = NodeId::new();
            let parent = if i % 3 == 0 { page } else { prev };
            ws.apply(op(
                &g,
                Op::Create {
                    node,
                    parent,
                    position: Fractional::first(),
                },
            ))
            .unwrap();
            let update = ws.build_text_replace_update(node, &format!("block {p}-{i}"));
            ws.apply(op(
                &g,
                Op::Edit {
                    node,
                    text_op: update,
                },
            ))
            .unwrap();
            prev = node;
        }
    }
    ws
}

#[test]
fn a_generated_workspace_projects_every_block_with_its_page() {
    let ws = big_workspace(4, 9);
    let model = build_read_model(&ws);
    assert_eq!(model.pages.len(), 4);
    assert_eq!(model.blocks.len(), 36);
    assert!(model.blocks.iter().all(|b| b.page.starts_with("page-")));
}

/// `cargo test -p outl-plugins --release -- --ignored --nocapture projection_time`
#[test]
#[ignore = "timing probe, run by hand in release"]
fn projection_time_on_a_big_workspace() {
    let built = Instant::now();
    let ws = big_workspace(6600, 10);
    println!("built in {:?}", built.elapsed());

    let started = Instant::now();
    let model = build_read_model(&ws);
    println!(
        "build_read_model: {:?} for {} pages / {} blocks",
        started.elapsed(),
        model.pages.len(),
        model.blocks.len()
    );
    assert_eq!(model.pages.len(), 6600);
}
