use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::property::PropValue;

use super::*;
use crate::block::append_block;
use crate::page::{open_or_create, set_property, PageKind};
use crate::scan_count::counted;

fn ws() -> (Workspace, HlcGenerator) {
    let actor = ActorId::new();
    (
        Workspace::open_in_memory(actor).expect("in-memory workspace"),
        HlcGenerator::new(actor),
    )
}

/// `count` pages, each with a nested block and properties that arrived
/// as real `Op::SetProp` bodies, plus a neighbour whose properties must
/// not leak into anyone's rows.
fn pages(w: &mut Workspace, hlc: &HlcGenerator, count: usize) -> Vec<NodeId> {
    let stranger = open_or_create(w, hlc, "stranger", "Stranger", PageKind::Page).expect("page");
    let alien = append_block(w, hlc, Some(stranger), Some("alien")).expect("block");
    set_property(w, hlc, alien, "leak", Some(PropValue::Text("no".into()))).expect("prop");

    (0..count)
        .map(|i| {
            let page =
                open_or_create(w, hlc, &format!("page-{i}"), "P", PageKind::Page).expect("page");
            let top =
                append_block(w, hlc, Some(page), Some(&format!("TODO top {i}"))).expect("top");
            let child = append_block(w, hlc, Some(top), Some("child [[link]]")).expect("child");
            append_block(w, hlc, Some(page), Some("second")).expect("second");
            set_property(w, hlc, top, "zeta", Some(PropValue::Text("z".into()))).expect("prop");
            set_property(w, hlc, top, "alpha", Some(PropValue::Tag("a".into()))).expect("prop");
            set_property(
                w,
                hlc,
                child,
                "people",
                Some(PropValue::List(vec![
                    PropValue::Tag("ana".into()),
                    PropValue::Tag("bruno".into()),
                ])),
            )
            .expect("prop");
            page
        })
        .collect()
}

#[test]
fn project_outlines_equals_project_outline_per_page() {
    let (mut w, hlc) = ws();
    let parents = pages(&mut w, &hlc, 4);
    let batch = project_outlines_with_page_props(&w, &parents, usize::MAX);
    assert_eq!(batch.len(), parents.len());
    for &page in &parents {
        let page_out = &batch[&page];
        assert_eq!(page_out.hidden, 0);
        assert_eq!(
            serde_json::to_value(&page_out.rows).expect("json"),
            serde_json::to_value(super::super::project_outline(&w, page)).expect("json"),
            "the batch and the per-page projection disagree for {page}"
        );
    }
}

#[test]
fn project_outlines_scans_nodes_and_properties_once_per_batch() {
    let (mut w, hlc) = ws();
    let parents = pages(&mut w, &hlc, 5);
    let (out, nodes, props) = counted(|| project_outlines_with_page_props(&w, &parents, 200));
    assert_eq!(out.len(), 5);
    assert_eq!(nodes, 1, "one iter_nodes pass for five pages");
    assert_eq!(props, 1, "one iter_properties pass for five pages");
}

#[test]
fn project_outlines_caps_rows_and_reports_hidden() {
    let (mut w, hlc) = ws();
    let big = open_or_create(&mut w, &hlc, "big", "Big", PageKind::Page).expect("page");
    for i in 0..30 {
        let b = append_block(&mut w, &hlc, Some(big), Some(&format!("row {i}"))).expect("row");
        append_block(&mut w, &hlc, Some(b), Some("kid")).expect("kid");
    }
    let small = open_or_create(&mut w, &hlc, "small", "Small", PageKind::Page).expect("page");
    append_block(&mut w, &hlc, Some(small), Some("only")).expect("row");

    let out = project_outlines_with_page_props(&w, &[big, small, NodeId::new()], 10);
    let big_page = &out[&big];
    let rows = &big_page.rows;
    let shown: usize = rows.iter().map(|n| 1 + n.children.len()).sum();
    assert_eq!(shown, 10, "depth-first: five rows with their child");
    assert_eq!(big_page.hidden, 60 - 10);
    assert_eq!(rows[0].text, "row 0");
    assert_eq!(out[&small].hidden, 0, "a page under the cap loses nothing");
    assert_eq!(out[&small].rows.len(), 1);
}

#[test]
fn page_props_ride_the_same_single_pass_and_equal_page_properties() {
    let (mut w, hlc) = ws();
    let parents = pages(&mut w, &hlc, 5);
    for (i, &page) in parents.iter().enumerate() {
        set_property(
            &mut w,
            &hlc,
            page,
            "zz",
            Some(PropValue::Text(format!("v{i}"))),
        )
        .expect("p");
        set_property(
            &mut w,
            &hlc,
            page,
            "icon",
            Some(PropValue::Text("x".into())),
        )
        .expect("p");
    }
    let (out, nodes, props) =
        counted(|| project_outlines_with_page_props(&w, &parents, usize::MAX));
    assert_eq!((nodes, props), (1, 1), "page props must not add a scan");
    for &page in &parents {
        assert_eq!(
            out[&page].page_properties,
            crate::property::page_properties(&w, page),
            "the batch and page_properties disagree for {page}"
        );
        assert!(!out[&page].page_properties.is_empty());
    }
}

#[test]
fn a_folded_block_spends_one_row_not_its_subtree() {
    let (mut w, hlc) = ws();
    let page = open_or_create(&mut w, &hlc, "fold", "Fold", PageKind::Page).expect("page");
    let folded = append_block(&mut w, &hlc, Some(page), Some("folded")).expect("b");
    for i in 0..250 {
        append_block(&mut w, &hlc, Some(folded), Some(&format!("hid {i}"))).expect("k");
    }
    crate::collapsed::set_block_collapsed(&mut w, &hlc, folded, true).expect("fold");
    for i in 0..10 {
        append_block(&mut w, &hlc, Some(page), Some(&format!("vis {i}"))).expect("v");
    }
    let out = project_outlines_with_page_props(&w, &[page], 200);
    let p = &out[&page];
    let rows = &p.rows;
    assert_eq!(rows.len(), 11, "the folded block and every visible sibling");
    assert!(rows[0].children.is_empty());
    assert_eq!(p.hidden, 0, "nothing visible is missing");
}
