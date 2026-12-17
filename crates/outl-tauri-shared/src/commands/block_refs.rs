//! Incoming block references: the IPC adapter over `outl_actions::block_refs`.
//!
//! Nothing here decides what counts as a reference or how many. Both
//! bodies read the shared disk index (`WorkspaceIndex::block_refs_to`),
//! the same cached slot `resolve_embeds` and `copy_block_ref` use, so a
//! page load pays one batched call and never one per block.

use std::collections::HashMap;

use outl_actions::{block_ref_backlinks as rows_for, block_ref_counts as counts_for, Backlink};
use outl_actions::{list_pages, PageMeta};
use outl_core::id::NodeId;

use crate::helpers::parse_node_id;
use crate::host::AppHost;
use crate::offload;

/// How many distinct blocks cite each of `ids`; blocks nobody cites are
/// absent from the reply. An id that does not parse is skipped, so one
/// stale id in a page's batch cannot blank the other counts.
pub async fn block_ref_counts<S: AppHost>(
    state: &S,
    ids: Vec<String>,
) -> Result<HashMap<String, u32>, String> {
    let nodes: Vec<NodeId> = ids.iter().filter_map(|s| parse_node_id(s).ok()).collect();
    if nodes.is_empty() {
        return Ok(HashMap::new());
    }
    crate::disk_index::offload_with_disk_index(state, "block_ref_counts", move |index| {
        Ok(counts_for(index, &nodes)
            .into_iter()
            .map(|(id, n)| (id.to_string(), u32::try_from(n).unwrap_or(u32::MAX)))
            .collect())
    })
    .await
}

/// The blocks citing `id`, as the rows the page backlinks panel renders.
///
/// Called only when the user opens a count. The workspace lock is taken
/// briefly for the page list and released before the index is read, the
/// order `page_backlinks` documents.
pub async fn block_ref_backlinks<S: AppHost>(
    state: &S,
    id: String,
) -> Result<Vec<Backlink>, String> {
    let node = parse_node_id(&id)?;
    let workspace = state.workspace_arc();
    let metas = offload::run("block_ref_backlinks", move || {
        offload::locked(&workspace, |ws| Ok(list_pages(ws)))
    })
    .await?;
    let by_slug: HashMap<String, PageMeta> =
        metas.into_iter().map(|m| (m.slug.clone(), m)).collect();
    let root = state.storage_root()?;
    crate::disk_index::offload_with_disk_index(state, "block_ref_backlinks", move |index| {
        Ok(rows_for(index, &root, node, |slug| {
            by_slug.get(slug).cloned()
        }))
    })
    .await
}
