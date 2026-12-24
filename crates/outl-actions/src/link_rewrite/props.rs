//! Property-value half of the link rewrite: which `[[from]]` refs inside
//! block and page property values get respelled.

use std::collections::HashMap;

use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use super::{scan, LinkRewriteReport, PageNames, SkippedRef};
use crate::page::SLUG_KEY;
use crate::property_value::is_page_link_key;
use crate::template::FROM_TEMPLATE_KEY;
use crate::tree::{renderable_prop_value, sort_in_presentation_order};

/// The property values of `blocks` that mention `from`, as
/// `(block, key, new value)` in walk order, keys alphabetical.
///
/// Only `[[ref]]` / `![[ref]]` count in a value, never `#tag`: that is the
/// backlinks rule ([`crate::backlinks_keys::mentions_of`]), and a rename
/// must not rewrite what backlinks do not read. `from-template::` holds a
/// slug and is skipped for the same reason.
pub(super) fn plan_prop_edits(
    workspace: &Workspace,
    blocks: &[NodeId],
    from: &PageNames,
    to: &PageNames,
    resolves_to_other: &dyn Fn(&str) -> bool,
    report: &mut LinkRewriteReport,
) -> Vec<(NodeId, String, String)> {
    let mut candidates: HashMap<NodeId, Vec<(String, String)>> = HashMap::new();
    for (node, key, raw) in workspace.tree().iter_properties() {
        if key == FROM_TEMPLATE_KEY {
            continue;
        }
        let Some(value) = renderable_prop_value(raw).filter(|v| v.contains("[[")) else {
            continue;
        };
        candidates
            .entry(node)
            .or_default()
            .push((key.to_string(), value));
    }
    let mut edits = Vec::new();
    for &node in blocks {
        let Some(mut props) = candidates.remove(&node) else {
            continue;
        };
        if workspace.tree().property(node, SLUG_KEY).is_some() {
            props.retain(|(key, _)| is_page_link_key(key));
        }
        sort_in_presentation_order(&mut props);
        for (key, value) in props {
            let found = scan(&value, from, to, resolves_to_other, true);
            for name in found.skipped {
                let skip = SkippedRef {
                    block_id: node.to_string(),
                    name,
                };
                // One entry per (block, name), even when the text and a
                // property (or two properties) both mention it.
                if !report.skipped_namespace_refs.contains(&skip) {
                    report.skipped_namespace_refs.push(skip);
                }
            }
            if let Some(new_value) = found.rewritten {
                edits.push((node, key, new_value));
            }
        }
    }
    edits
}
