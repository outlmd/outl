//! The tags a page declares on itself, through its `tags::` property.
//!
//! A page is tagged two ways: a `#tag` in one of its blocks, and the
//! page-level `tags:: #produto #2026-q2` that `docs/markdown-format.md`
//! documents and the importers write. The tag index and the query
//! filter only ever read the first, so a page tagged the second way was
//! invisible to `outl tag pages` and `outl query --tag` while
//! `--prop tags=…` found it ([issue 649](https://github.com/outlmd/outl/issues/649)).
//!
//! The value is read by [`outl_md::tags_property_names`], never split
//! here: one owner of what a `tags::` value names.

use outl_core::id::NodeId;
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;

/// The page-level tag list key.
pub const TAGS_KEY: &str = "tags";

/// The tag names `page`'s `tags::` property declares, without the
/// leading `#`, in order and deduplicated. Empty when the property is
/// unset.
///
/// One property read: this is asked once per page by the tag index and
/// by every `--tag` filter, so it must not walk the subtree.
pub fn page_tags(workspace: &Workspace, page: NodeId) -> Vec<String> {
    let Some(value) = workspace.tree().property(page, TAGS_KEY) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    collect(value, &mut out);
    out
}

/// Text is a list to parse; a structured `Tag` / `PageRef` is already
/// one name (`PageRef("Multi Word")` must not split on its space).
fn collect(value: &PropValue, out: &mut Vec<String>) {
    let mut push = |name: String| {
        if !out.contains(&name) {
            out.push(name);
        }
    };
    match value {
        PropValue::Text(s) => outl_md::tags_property_names(s).into_iter().for_each(push),
        PropValue::Tag(s) | PropValue::PageRef(s) => {
            let name = s.trim().trim_start_matches('#').trim();
            if !name.is_empty() {
                push(name.to_string());
            }
        }
        PropValue::List(items) => {
            for item in items {
                collect(item, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{open_or_create, set_property, PageKind};
    use outl_core::hlc::HlcGenerator;
    use outl_core::id::ActorId;

    fn page_with(value: Option<PropValue>) -> (Workspace, NodeId) {
        let actor = ActorId::new();
        let mut w = Workspace::open_in_memory(actor).expect("workspace");
        let hlc = HlcGenerator::new(actor);
        let id = open_or_create(&mut w, &hlc, "roadmap", "Roadmap", PageKind::Page).expect("page");
        if value.is_some() {
            set_property(&mut w, &hlc, id, TAGS_KEY, value).expect("tags");
        }
        (w, id)
    }

    #[test]
    fn a_page_without_tags_has_none() {
        let (w, id) = page_with(None);
        assert!(page_tags(&w, id).is_empty());
    }

    #[test]
    fn a_text_tags_property_is_read_as_a_list() {
        let (w, id) = page_with(Some(PropValue::Text("#product #q2".into())));
        assert_eq!(page_tags(&w, id), ["product", "q2"]);
    }

    #[test]
    fn a_structured_value_is_read_item_by_item() {
        let (w, id) = page_with(Some(PropValue::List(vec![
            PropValue::Tag("product".into()),
            PropValue::PageRef("Multi Word".into()),
            PropValue::Text("#q2 #product".into()),
        ])));
        assert_eq!(page_tags(&w, id), ["product", "Multi Word", "q2"]);
    }
}
