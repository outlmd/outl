//! The two reads behind the continuous journal: which days exist, and a
//! read-only preview of a few of them.
//!
//! **Nothing here decides which days belong or what a block row looks
//! like.** The spine is `outl_actions::journal_spine`, the rows are
//! `outl_actions::project_outlines_with_page_props`; this module is the validation, the
//! lock and the offload.
//!
//! **Read-only, on purpose.** Neither command calls `view_in` or
//! `reproject_stale_md`, so scrolling never writes a `.md`, and a day
//! that is not in the tree comes back as `{slug, view: None}` instead of
//! being created. Re-projection waits for `open_existing_page`, at the
//! moment a day takes focus.
//!
//! **One lock per command, not per day.** A lock per day would repeat
//! the global scans (root children, parent index, property map) on every
//! acquisition; the batch pays each once, page properties included, and its size
//! ([`STREAM_BATCH_MAX`]) is the bound on how long a keystroke waits.

use outl_actions::{
    iso_date_from_slug, journal_roots, journal_spine as spine_of, page_meta,
    project_outlines_with_page_props, PREVIEW_MAX_ROWS, STREAM_BATCH_MAX,
};
use outl_config::BacklinksOrder;
use outl_core::workspace::Workspace;
use serde::Serialize;

use crate::helpers::page_view_from_tree_parts;
use crate::host::AppHost;
use crate::offload;
use crate::state::PageView;

/// One day of a [`journal_stream_days`] batch.
#[derive(Debug, Clone, Serialize)]
pub struct StreamDayReply {
    pub slug: String,
    /// `None` when the day is not in the tree (it vanished between the
    /// spine and the batch). Never an error, and the day is never
    /// created.
    pub view: Option<PageView>,
    /// Rows left out beyond [`PREVIEW_MAX_ROWS`].
    pub hidden_rows: u32,
}

/// Refuses anything but a canonical `YYYY-MM-DD` slug.
fn iso_date(slug: &str) -> Result<chrono::NaiveDate, String> {
    iso_date_from_slug(slug).ok_or_else(|| format!("not an ISO journal slug: {slug}"))
}

/// Journal slugs with written content strictly before `before`, newest
/// first. Read-only.
pub async fn journal_spine<S: AppHost>(state: &S, before: String) -> Result<Vec<String>, String> {
    let before = iso_date(&before)?;
    let workspace = state.workspace_arc();
    offload::run("journal_spine", move || {
        offload::locked(&workspace, |ws| Ok(spine_of(ws, before)))
    })
    .await
}

/// A read-only preview of each of `slugs`, in the order asked.
pub async fn journal_stream_days<S: AppHost>(
    state: &S,
    slugs: Vec<String>,
) -> Result<Vec<StreamDayReply>, String> {
    if slugs.len() > STREAM_BATCH_MAX {
        return Err(format!(
            "a stream batch holds at most {STREAM_BATCH_MAX} days, got {}",
            slugs.len()
        ));
    }
    for slug in &slugs {
        iso_date(slug)?;
    }
    let workspace = state.workspace_arc();
    // Once per batch, outside the lock: a config read is a disk read. It is
    // only the default; the workspace's synced order wins when it has one
    // (one hash lookup, inside the lock the batch already takes).
    let default_order = outl_config::load().display.backlinks_order;
    offload::run("journal_stream_days", move || {
        offload::locked(&workspace, |ws| {
            let order = outl_actions::view_prefs::backlinks_order(ws).unwrap_or(default_order);
            Ok(stream_days_in(ws, &slugs, order))
        })
    })
    .await
}

/// The batch body: one root scan, one outline projection, any number of
/// days. `order` is a parameter so it cannot be re-read per day.
pub fn stream_days_in(
    workspace: &Workspace,
    slugs: &[String],
    order: BacklinksOrder,
) -> Vec<StreamDayReply> {
    let roots = journal_roots(workspace, slugs);
    let parents: Vec<_> = roots.values().copied().collect();
    // Page properties come out of this same pass: asking
    // `property::page_properties` per day would scan the whole property
    // map once per day, under the lock.
    let mut pages = project_outlines_with_page_props(workspace, &parents, PREVIEW_MAX_ROWS);
    slugs
        .iter()
        .map(|slug| {
            let day = roots.get(slug).and_then(|&root| {
                let meta = page_meta(workspace, root)?;
                let page = pages.remove(&root).unwrap_or_default();
                let view = page_view_from_tree_parts(meta, page.rows, page.page_properties, order);
                Some((view, page.hidden))
            });
            let (view, hidden) = day.unzip();
            StreamDayReply {
                slug: slug.clone(),
                view,
                hidden_rows: hidden.map_or(0, |h| u32::try_from(h).unwrap_or(u32::MAX)),
            }
        })
        .collect()
}
