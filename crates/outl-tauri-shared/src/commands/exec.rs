//! `run_code_block` command body — the Tauri side of
//! `outl_actions::exec::run_code_block`.
//!
//! All the real work — walking the outline, resolving the page's `.md`
//! path, calling `outl_exec::run_block_at_index`, building the
//! Serde-friendly outcome — happens in `outl-actions` so every client
//! shares the same flow. This body owns only:
//!
//! - argument parsing (`String` → `NodeId`)
//! - the `AppHost` lookup (workspace + storage_root + hlc + registry)
//! - composing the refreshed [`PageView`] into the wire reply
//!
//! **Every command here is `async`.** The claim this module used to
//! carry — that Tauri serves synchronous commands from a worker pool —
//! is false: a `#[tauri::command]` without `async fn` is registered
//! `ExecutionContext::Blocking` and runs on the IPC thread, which under
//! `wry` is the UI main thread. Running a user's code block, or building
//! a `WorkspaceIndex` from disk, there stalls every other `invoke` and on
//! iOS trips the 10s scene-update watchdog. All three now clone what they
//! need out of the host and run the blocking half on the pool
//! ([`crate::offload`]).
//!
//! That moves the *stall*, not the mutex: `run_code_block` and
//! `run_auto_run_blocks` still hold the workspace lock for the whole
//! execution, because `outl_exec` writes the result subblock through it.
//! The sweep reads its workspace index before taking that lock.
//! The win is that an edit now waits on a lock instead of on a thread
//! that cannot even deliver the keystroke.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use outl_actions::{
    apply_page_md_with_sidecar_if_stale, page_meta as page_meta_action,
    read_page_outline_with_workspace, run_code_block as action_run_code_block, BacklinkIndex,
    ExecOutputDto, RunCodeBlockOutcome,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;
use outl_exec::{extract_fence, run_block_at_index, RuntimeRegistry};
use outl_md::index::WorkspaceIndex;
use outl_md::lang;
use parking_lot::Mutex;
use serde::Serialize;
use tracing::warn;

use crate::commit::discard_slot;
use crate::disk_index::{with_disk_index, DiskIndexSlot};
use crate::helpers::{build_page_view, parse_node_id};
use crate::host::AppHost;
use crate::offload;
use crate::projection::ProjectionBarrier;
use crate::state::PageView;

/// Wire reply for `run_code_block`. Adds the [`PageView`] to the shared
/// [`RunCodeBlockOutcome`] so the frontend re-renders in a single
/// round-trip.
#[derive(Debug, Clone, Serialize)]
pub struct RunCodeBlockReply {
    /// The detected language (`"python"`, `"lisp"`, …).
    pub language: String,
    /// Successful execution payload, or `None` when the runtime bailed
    /// before producing output.
    pub result_ok: Option<ExecOutputDto>,
    /// Infrastructure / runtime-not-found message, when applicable.
    pub error: Option<String>,
    /// Refreshed view of the page so the frontend re-renders without a
    /// follow-up `open_page_by_slug` round-trip — `outl-exec` already
    /// wrote the result subblock and reconciled with the op log.
    pub view: PageView,
}

/// Everything an off-thread `exec` body needs from the host.
///
/// Cloned out of the borrowed `AppHost` **before** the `await`, because a
/// blocking task has to be `'static` and `AppHost` hands out borrows.
/// Cloning the [`HlcGenerator`] is the subtle one, and it is safe: its
/// state is an `Arc<Mutex<_>>`, so a clone is the *same* generator — not
/// a second one issuing duplicate `(time, counter, actor)` triples on one
/// actor id, which is op identity and would make `Workspace::apply` dedup
/// one of the two away.
struct ExecHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    root: PathBuf,
    hlc: HlcGenerator,
    registry: Arc<RuntimeRegistry>,
    /// The host's cached backlink index, so a run refreshes it inside its
    /// own workspace lock rather than taking that lock a second time.
    backlinks: Option<Arc<Mutex<Option<BacklinkIndex>>>>,
    /// The warm index the read-only commands share, when the host keeps one.
    disk_index: Option<Arc<DiskIndexSlot>>,
    /// Waits for queued projections, so the index sees the last commit.
    barrier: Option<ProjectionBarrier>,
}

impl ExecHost {
    fn of<S: AppHost>(state: &S) -> Result<Self, String> {
        Ok(Self {
            workspace: state.workspace_arc(),
            root: state.storage_root()?,
            hlc: state.hlc().clone(),
            registry: state.exec_registry(),
            backlinks: state.backlink_index(),
            disk_index: state.disk_index(),
            barrier: state.projection_writer().map(|w| w.barrier()),
        })
    }

    /// Patch (`patched == true`) or drop the backlink index for a page a
    /// run just wrote to: `BacklinkRefresh::PatchPage`'s rule, taken by
    /// hand because a run does not go through the commit pipeline.
    ///
    /// Called with the run's own workspace guard still held, which is the
    /// order every commit takes (workspace → index), so it serializes with
    /// `page_backlinks`' rebuild. Taking the lock again after the run
    /// instead parked the reply behind whatever grabbed it in between,
    /// another fence's whole execution included, on an async worker.
    ///
    /// The patch half is `commit::reindex_backlink_page` with the slot in
    /// hand instead of the host, because this runs on the blocking pool
    /// where only owned handles reach.
    fn refresh_backlinks(&self, ws: &Workspace, page: NodeId, patched: bool) {
        let Some(slot) = &self.backlinks else {
            return;
        };
        if !patched {
            discard_slot(slot);
            return;
        }
        let Some(meta) = page_meta_action(ws, page) else {
            return;
        };
        if let Some(index) = slot.lock().as_mut() {
            index.reindex_page_from_disk(&meta, &self.root);
        }
    }

    /// The page as the client renders it, read under a brief lock.
    fn view(&self, page: NodeId) -> Result<PageView, String> {
        offload::locked(&self.workspace, |ws| {
            build_page_view(ws, &self.root, page).map_err(|e| e.to_string())
        })
    }
}

pub async fn run_code_block<S: AppHost>(
    state: &S,
    page_id: String,
    block_id: String,
) -> Result<RunCodeBlockReply, String> {
    let host = ExecHost::of(state)?;
    let page = parse_node_id(&page_id)?;
    let block = parse_node_id(&block_id)?;

    offload::run("run_code_block", move || {
        offload::locked_mut(&host.workspace, |ws| {
            let reply = run_and_view(&host, ws, page, block);
            // An `Ok` means the result subblock is on disk
            // (`run_block_at_index` writes the `.md` itself, a `call:`
            // fence projects inline), so the page is patched from that
            // file; anything else may have applied ops without the
            // projection, so the index is dropped. Without this a Run from
            // a backlink row refetched the cached index and the
            // `> **result:**` children never appeared.
            host.refresh_backlinks(ws, page, reply.is_ok());
            reply
        })
    })
    .await
}

/// The run itself and the view it hands back, under the caller's lock.
fn run_and_view(
    host: &ExecHost,
    ws: &mut Workspace,
    page: NodeId,
    block: NodeId,
) -> Result<RunCodeBlockReply, String> {
    let RunCodeBlockOutcome {
        language,
        result_ok,
        error,
    } = action_run_code_block(ws, &host.hlc, &host.root, &host.registry, page, block)
        .map_err(|e| e.to_string())?;

    if let Some(msg) = error.as_ref() {
        warn!("run_code_block runtime error: {msg}");
    }

    let view = build_page_view(ws, &host.root, page).map_err(|e| e.to_string())?;
    Ok(RunCodeBlockReply {
        language,
        result_ok,
        error,
        view,
    })
}

/// Wire reply for `run_auto_run_blocks`.
#[derive(Debug, Clone, Serialize)]
pub struct AutoRunReply {
    /// How many blocks were executed.
    pub ran: usize,
    /// Refreshed view after running query blocks.
    pub view: PageView,
}

/// Resolve a batch of block-ref handles (`blk-XXXXXX`) to their source
/// content. One reply serves both surfaces the handle can appear in:
/// `((blk-…))` inline refs render `text`; `!((blk-…))` embeds render
/// `text` plus the `children` subtree, mirroring the TUI.
/// Wire reply for `resolve_embeds`.
#[derive(Debug, Clone, Serialize)]
pub struct EmbedContent {
    pub handle: String,
    pub text: String,
    pub page_slug: String,
    /// The source block's stable id, what a client selects after opening
    /// `page_slug` when the user follows the ref or embed.
    pub block_id: String,
    /// `"todo"`, `"doing"`, `"done"`, or `None` when the block is not a task.
    pub status: Option<String>,
    /// The source block's subtree, projected with inline tokens so an
    /// embed surface can expand it exactly as the source page would.
    /// Empty for a leaf block. Ids are transient (see
    /// [`outl_actions::project_parsed_subtree`]) — the subtree is a
    /// read-only, re-resolved-on-navigation view, never a mutation target.
    pub children: Vec<outl_actions::OutlineNode>,
}

/// Sweep the current page for blocks whose fence language has
/// `auto_run() == true` (query blocks) and execute them. Returns the
/// refreshed [`PageView`].
pub async fn run_auto_run_blocks<S: AppHost>(
    state: &S,
    page_id: String,
) -> Result<AutoRunReply, String> {
    let host = ExecHost::of(state)?;
    let page = parse_node_id(&page_id)?;
    offload::run("run_auto_run_blocks", move || {
        auto_run_on_page(&host, page, &page_id)
    })
    .await
}

/// The blocking half of [`run_auto_run_blocks`], split out so the async
/// entry point stays the three lines that move host handles onto the
/// pool.
///
/// This runs on every page open, while the user may be typing, so the
/// workspace-wide index is read **between** two short holds of the
/// workspace lock and never under one: a commit waits for the page's own
/// blocks to run, not for every `.md` in the graph. Reading it under the
/// lock would also deadlock, since the index waits for queued projections
/// and the projection worker takes that lock to write them.
fn auto_run_on_page(host: &ExecHost, page: NodeId, page_id: &str) -> Result<AutoRunReply, String> {
    let registry = &host.registry;
    let auto_run_langs: Vec<String> = registry
        .languages()
        .filter(|lang| registry.get(lang).map(|r| r.auto_run()).unwrap_or(false))
        .map(String::from)
        .collect();

    let has_targets = !auto_run_langs.is_empty()
        && offload::locked(&host.workspace, |ws| {
            Ok(!auto_run_targets(host, ws, page, page_id, &auto_run_langs)?.is_empty())
        })?;
    if !has_targets {
        let view = host.view(page)?;
        return Ok(AutoRunReply { ran: 0, view });
    }

    let sweep = |index: Option<&WorkspaceIndex>| {
        offload::locked_mut(&host.workspace, |ws| {
            sweep_page(host, ws, page, page_id, &auto_run_langs, index)
        })
    };
    // Does any auto-run runtime actually read `ExecContext::index`?
    // Only `query` does today. One index for the whole sweep: a runtime
    // handed none builds its own, per block.
    let needs_index = auto_run_langs
        .iter()
        .filter_map(|lang| registry.get(lang))
        .any(|r| r.needs_workspace_index());
    // The **disk** index, not `outl_actions::index::derive`: deriving
    // reads `block_text` for every node, the lazy-boot materialization
    // that froze the app in #179.
    let ran = if needs_index {
        with_disk_index(
            host.disk_index.as_deref(),
            host.barrier.as_ref(),
            &host.root,
            |index| sweep(Some(index)),
        )?
    } else {
        sweep(None)?
    };

    let view = host.view(page)?;
    Ok(AutoRunReply { ran, view })
}

/// Flat positions, in the page's `.md`, of the blocks that run on open.
fn auto_run_targets(
    host: &ExecHost,
    ws: &Workspace,
    page: NodeId,
    page_id: &str,
    auto_run_langs: &[String],
) -> Result<Vec<usize>, String> {
    let meta = page_meta_action(ws, page).ok_or_else(|| format!("page not found: {page_id}"))?;
    let outline =
        read_page_outline_with_workspace(&host.root, &meta, ws).map_err(|e| e.to_string())?;
    let mut targets = Vec::new();
    collect_auto_run_flat_indices(&outline.nodes, auto_run_langs, &mut 0, &mut targets);
    Ok(targets)
}

/// Run every auto-run block on the page, under the caller's lock.
/// Returns how many ran.
fn sweep_page(
    host: &ExecHost,
    ws: &mut Workspace,
    page: NodeId,
    page_id: &str,
    auto_run_langs: &[String],
    index: Option<&WorkspaceIndex>,
) -> Result<usize, String> {
    // `run_block_at_index` reads the `.md` and reconciles it back into the
    // op log, so a file that is behind the tree (a commit whose projection
    // is still queued, a peer's ops) would undo what it is missing. Same
    // refresh `run_code_block` makes, and a refusal propagates: a page out
    // of sync with its log must not execute.
    apply_page_md_with_sidecar_if_stale(ws, &host.root, page).map_err(|e| e.to_string())?;

    // Asked again: the page may have changed while the index was read, and
    // a position is only good for the file it was read from.
    let targets = auto_run_targets(host, ws, page, page_id, auto_run_langs)?;
    if targets.is_empty() {
        return Ok(0);
    }
    let meta = page_meta_action(ws, page).ok_or_else(|| format!("page not found: {page_id}"))?;
    let md_path = outl_actions::journal::page_md_path(&host.root, &meta);
    let orphans_log = host.root.join(".outl").join("orphans.log");
    let mut count = 0usize;
    for idx in targets {
        if let Err(e) = run_block_at_index(
            ws,
            &host.hlc,
            &md_path,
            idx,
            &host.registry,
            Some(&orphans_log),
            index,
        ) {
            warn!("auto-run block {idx} failed: {e}");
        } else {
            count += 1;
        }
    }
    // Any attempt may have rewritten the `.md`. Always a patch, never a
    // drop: this runs on every page load, and a failing fence there must
    // not cost every navigation a full index rebuild (invariant 15). The
    // index is a projection of the `.md`, so reading that file back is
    // right whether a block wrote it or failed first.
    host.refresh_backlinks(ws, page, true);
    Ok(count)
}

/// Batch-resolve embed handles to their source content.
///
/// Async: it reads the workspace index off disk, and the desktop fires
/// it on every navigation to resolve the page's `((refs))`
/// ([`crate::offload`]). The index is the host's shared one
/// ([`crate::disk_index`]), revalidated rather than rebuilt, so a warm
/// call re-reads only what changed. It takes no workspace lock at all.
pub async fn resolve_embeds<S: AppHost>(
    state: &S,
    handles: Vec<String>,
) -> Result<HashMap<String, EmbedContent>, String> {
    crate::disk_index::offload_with_disk_index(state, "resolve_embeds", move |index| {
        let mut result = HashMap::new();
        for handle in &handles {
            if let Some(entry) = index.resolve_block_ref(handle) {
                let (status, text) = split_todo_prefix(&entry.text);
                let mut children = outl_actions::project_parsed_subtree(&entry.children);
                outl_actions::truncate_children_depth(
                    &mut children,
                    outl_actions::SUBTREE_MAX_DEPTH,
                );
                result.insert(
                    handle.clone(),
                    EmbedContent {
                        handle: entry.ref_handle.clone(),
                        text,
                        page_slug: entry.source_slug.clone(),
                        block_id: entry.id.to_string(),
                        status,
                        children,
                    },
                );
            }
        }
        Ok(result)
    })
    .await
}

/// Wire reply for `resolve_page_embeds` — the page-level twin of
/// [`EmbedContent`], for the `![[page]]` token (issue #190).
#[derive(Debug, Clone, Serialize)]
pub struct PageEmbedContent {
    /// Slug the name resolved to.
    pub slug: String,
    /// The page's display title (its `title::`, or the slug when unset).
    pub title: String,
    /// The page's top-level blocks, projected with inline tokens and
    /// capped at `outl_actions::SUBTREE_MAX_DEPTH` — the same projection and
    /// the same cap as [`EmbedContent::children`], so an embed renders
    /// what the source page renders. Ids are transient (see
    /// [`outl_actions::project_parsed_subtree`]): the expansion is a
    /// read-only view re-resolved on navigation, never a mutation
    /// target.
    pub blocks: Vec<outl_actions::OutlineNode>,
}

/// Batch-resolve `![[page]]` names to their target page's title and
/// top-level blocks.
///
/// Async for [`resolve_embeds`]'s reasons, which are the same ones, and
/// off the same shared index ([`crate::disk_index`]). It takes no
/// workspace lock either — the index and the page both come straight
/// off the projection.
///
/// **Keyed by the name as written in the token**, not by slug: the
/// renderer holds `token.value`, the same way it holds the handle for
/// [`resolve_embeds`]. A name that resolves to no page is omitted,
/// exactly like an unresolvable block handle, and the client falls back
/// to showing the raw token.
pub async fn resolve_page_embeds<S: AppHost>(
    state: &S,
    names: Vec<String>,
) -> Result<HashMap<String, PageEmbedContent>, String> {
    crate::disk_index::offload_with_disk_index(state, "resolve_page_embeds", move |index| {
        let mut result = HashMap::new();
        for name in &names {
            let Some(entry) = page_for_name(index, name) else {
                continue;
            };
            let Some(blocks) = page_top_level_blocks(&entry.path) else {
                continue;
            };
            result.insert(
                name.clone(),
                PageEmbedContent {
                    slug: entry.slug.clone(),
                    title: entry.title.clone(),
                    blocks,
                },
            );
        }
        Ok(result)
    })
    .await
}

/// Resolve a `![[name]]` target to an indexed page — read-only, and
/// never creating one.
///
/// The ladder is `outl_actions::resolve::resolve_or_create_by_name`'s,
/// minus its last rung: a name with no page behind it is left out of the
/// reply, because rendering a block must never write to the op log.
///
/// 1. literal slug, for a name the user already typed as one;
/// 2. `slugify(name)`, which is what `[[Ideas]]` and `[[os/linux]]`
///    land on — the slug is lowercased and `/`-folded;
/// 3. `title::`, then `alias::`. [`outl_md::index::WorkspaceIndex::by_title`]
///    owns that precedence (a page titled `NYC` keeps `![[NYC]]` from a
///    page merely aliased `NYC`), which is why this asks it instead of
///    scanning the page list.
///
/// The one case the by-name ladder reaches and this does not is a
/// case-differing name on a page whose slug no longer derives from its
/// title; that costs a `list_all` over every page's text there, and the
/// embed shows its raw token here rather than paying it on every
/// navigation.
fn page_for_name<'a>(
    index: &'a outl_md::index::WorkspaceIndex,
    name: &str,
) -> Option<&'a outl_md::index::PageEntry> {
    if let Some(entry) = index.by_slug(name) {
        return Some(entry);
    }
    let slug = outl_md::slug::slugify(name);
    if slug != name {
        if let Some(entry) = index.by_slug(&slug) {
            return Some(entry);
        }
    }
    index.by_title(name)
}

/// The page's top-level blocks, read off its `.md` and projected with
/// inline tokens.
///
/// A second read of one file the index already parsed, which is the
/// cheap half of the trade: the index keeps page *metadata*, so the
/// alternative is reconstructing an AST out of its block entries, whose
/// properties are case-folded for the query DSL and whose population
/// path skips a block whose sidecar hash went stale.
///
/// `None` for a file that cannot be read — the page is then omitted from
/// the reply, same as an unresolvable name. Nothing here writes, so
/// "cannot show it right now" is the honest answer; an empty outline
/// would claim the page is empty.
fn page_top_level_blocks(md_path: &Path) -> Option<Vec<outl_actions::OutlineNode>> {
    let text = std::fs::read_to_string(md_path).ok()?;
    let parsed = outl_md::parse::parse(&text);
    let mut blocks = outl_actions::project_parsed_subtree(&parsed.blocks);
    outl_actions::truncate_children_depth(&mut blocks, outl_actions::SUBTREE_MAX_DEPTH);
    Some(blocks)
}

/// Split `"TODO body"` / `"DOING body"` / `"DONE body"` into
/// `(Some("todo"|"doing"|"done"), "body")`, reusing the canonical
/// `outl_actions::split_todo` so the marker vocabulary stays
/// consistent — a new state reaches the GUI without a change here.
fn split_todo_prefix(raw: &str) -> (Option<String>, String) {
    let (state, body) = outl_actions::split_todo(raw);
    let status = state.map(|s| s.as_str().to_lowercase());
    (status, body.into())
}

fn collect_auto_run_flat_indices(
    blocks: &[outl_actions::OutlineNode],
    auto_run_langs: &[String],
    cursor: &mut usize,
    out: &mut Vec<usize>,
) {
    for b in blocks {
        if let Some(parts) = extract_fence(&b.text) {
            let canonical = lang::canonical(&parts.language).unwrap_or(&parts.language);
            if auto_run_langs.iter().any(|l| l == canonical) {
                out.push(*cursor);
            }
        }
        *cursor += 1;
        collect_auto_run_flat_indices(&b.children, auto_run_langs, cursor, out);
    }
}
