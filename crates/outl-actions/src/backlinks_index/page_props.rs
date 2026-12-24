//! The backlink row a page's own `key:: value` lines produce.
//!
//! One row per page, keyed by the page root's id, whatever the number of
//! properties that cite something. Blocks citing the same target keep their
//! own rows. Both builders feed this, so they cannot disagree.

use std::collections::BTreeMap;
use std::path::Path;

use outl_md::InlineToken;

use super::BacklinkIndex;
use crate::backlinks::Backlink;
use crate::backlinks_keys::mentions_of;
use crate::outline::OutlineNode;
use crate::page::PageMeta;
use crate::property_value::{page_props_with_refs, property_value_tokens};

pub(super) fn insert_page_props(
    index: &mut BacklinkIndex,
    meta: &PageMeta,
    source_path: &Path,
    properties: &[(String, String)],
) {
    let props = page_props_with_refs(properties);
    let keys = mentions_of("", &props);
    if keys.is_empty() {
        return;
    }
    let mut lines = Vec::with_capacity(props.len());
    let mut tokens = Vec::new();
    for (key, value) in &props {
        let lead = if lines.is_empty() { "" } else { "\n" };
        tokens.push(InlineToken::Plain {
            value: format!("{lead}{key}:: "),
        });
        tokens.extend(property_value_tokens(value).into_iter().flatten());
        lines.push(format!("{key}:: {value}"));
    }
    let text = lines.join("\n");
    let row = OutlineNode {
        id: meta.id.clone(),
        text: text.clone(),
        todo: None,
        collapsed: false,
        // Empty on purpose: the text already shows every value.
        properties: Vec::new(),
        property_tokens: BTreeMap::new(),
        tokens,
        table: None,
        children: Vec::new(),
    };
    index.insert(
        Backlink {
            block_id: meta.id.clone(),
            block_text: text,
            todo: None,
            source_page: Some(meta.clone()),
            source_block: row,
            source_block_path: Vec::new(),
            ancestors: Vec::new(),
            source_path: Some(source_path.to_path_buf()),
        },
        keys,
        None,
    );
}
