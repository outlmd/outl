//! RFC 0683 R2: a hand-typed view-state line in a `.md` never reaches the
//! op log, so it cannot overwrite the synced value.

use outl_core::id::NodeId;
use outl_core::op::Op;
use outl_md::diff::diff_to_ops_with_page_props;
use outl_md::parse::parse;
use outl_md::view_state::VIEW_STATE_KEYS;

fn set_prop_keys(props: &[(String, String)]) -> Vec<String> {
    let ast = parse("- a\n");
    let plan = diff_to_ops_with_page_props(
        &ast.blocks,
        &outl_md::matching::match_blocks(&ast.blocks, &[]).0,
        &[],
        NodeId::new(),
        "hash",
        &[],
        props,
        &|_| None,
    );
    plan.ops
        .iter()
        .filter_map(|op| match op {
            Op::SetProp { key, .. } => Some(key.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_hand_typed_view_state_line_never_overwrites_the_synced_value() {
    let mut props: Vec<(String, String)> = VIEW_STATE_KEYS
        .iter()
        .map(|k| (k.to_string(), "x".to_string()))
        .collect();
    props.push(("outl-backlinks-order".into(), "oldest".into()));
    props.push(("title".into(), "Hello".into()));
    assert_eq!(set_prop_keys(&props), vec!["title".to_string()]);
}
