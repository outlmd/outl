//! `outl backlinks …` — who references what.
//!
//! Page-level: `[[slug]]` and `[[title]]` mentions across the workspace.
//! Block-level: `((blk-XXXXXX))` references resolved via the workspace
//! block index.

use std::collections::HashMap;
use std::path::Path;

use clap::Subcommand;
use serde_json::{json, Value};

use outl_actions::{
    apply_page_md_with_sidecar_guarded, backlinks_for_page, build_backlink_index_with_unlinked,
    enclosing_page_id, find_by_slug, is_live, link_unlinked_mention, page_meta, sort_backlinks,
    ActionError, Backlink, PageMeta, UnlinkedRef,
};
use outl_core::hlc::HlcGenerator;
use outl_md::index::WorkspaceIndex;

use crate::cmd::block as block_cmd;
use crate::human::print_outline_node;
use crate::output::{codes, emit, ApiError};
use crate::ws::{self, WsCtx};

/// `outl backlinks …` subcommands.
#[derive(Subcommand, Debug)]
pub enum BacklinksCommand {
    /// Pages that mention `[[<slug>]]` or `[[<title>]]`.
    Page {
        /// Page slug.
        slug: String,
        /// List blocks that name the page without linking it.
        #[arg(long)]
        unlinked: bool,
        /// Turn the unlinked mention in this block into a `[[link]]`.
        #[arg(long, value_name = "BLOCK_ID", conflicts_with = "unlinked")]
        link: Option<String>,
        /// Force JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Blocks that reference `((blk-XXXXXX))`.
    Block {
        /// Block id (full ULID).
        id: String,
        /// Force JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Resolve `!((blk-XXXXXX))` recursively — source block + children.
    Embed {
        /// Block id or short handle (`blk-XXXXXX`).
        id_or_handle: String,
        /// Force JSON output.
        #[arg(long)]
        json: bool,
    },
}

/// Run a `outl backlinks …` invocation.
pub fn run(cmd: &BacklinksCommand, path: &Path) -> i32 {
    match cmd {
        BacklinksCommand::Page {
            slug,
            unlinked,
            link,
            json,
        } => {
            if let Some(block) = link {
                let result =
                    ws::open(path).and_then(|mut ctx| link_unlinked(&mut ctx, slug, block));
                emit(*json, result, print_linked)
            } else if *unlinked {
                let result = ws::open_read(path).and_then(|ctx| page_unlinked(&ctx, slug));
                emit(*json, result, print_unlinked)
            } else {
                let result = ws::open_read(path).and_then(|ctx| page(&ctx, slug));
                emit(*json, result, print_page)
            }
        }
        BacklinksCommand::Block { id, json } => {
            let result = ws::open_read(path).and_then(|ctx| block(&ctx, id));
            emit(*json, result, print_block)
        }
        BacklinksCommand::Embed { id_or_handle, json } => {
            let result = ws::open_read(path).and_then(|ctx| embed(&ctx, id_or_handle));
            emit(*json, result, print_embed)
        }
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

/// Page-level backlinks.
pub fn page(ctx: &WsCtx, slug: &str) -> Result<Value, ApiError> {
    let meta = find_page(ctx, slug)?;
    let mut links = backlinks_for_page(&ctx.workspace, &ctx.root, &meta);
    sort_for_display(ctx, &mut links);
    Ok(json!({
        "page": meta,
        "backlinks": links,
    }))
}

/// Blocks naming the page in plain text, in the linked list's order.
fn page_unlinked(ctx: &WsCtx, slug: &str) -> Result<Value, ApiError> {
    let meta = find_page(ctx, slug)?;
    let index = build_backlink_index_with_unlinked(&ctx.workspace, &ctx.root);
    let mut matched = HashMap::new();
    let mut links: Vec<Backlink> = index
        .unlinked_for_page(&ctx.workspace, &meta)
        .into_iter()
        .map(|row| {
            matched.insert(row.backlink.block_id.clone(), row.matched);
            row.backlink
        })
        .collect();
    sort_for_display(ctx, &mut links);
    let rows: Vec<UnlinkedRef> = links
        .into_iter()
        .map(|backlink| UnlinkedRef {
            matched: matched.remove(&backlink.block_id).unwrap_or_default(),
            backlink,
        })
        .collect();
    Ok(json!({
        "page": meta,
        "unlinked": rows,
    }))
}

/// Link the unlinked mention of `slug` found in `block`.
fn link_unlinked(ctx: &mut WsCtx, slug: &str, block: &str) -> Result<Value, ApiError> {
    let meta = find_page(ctx, slug)?;
    let node = block_cmd::parse_id(block)?;
    let source = enclosing_page_id(&ctx.workspace, node)
        .filter(|_| is_live(&ctx.workspace, node))
        .ok_or_else(|| {
            ApiError::new(codes::BLOCK_NOT_FOUND, format!("block {block} not in tree"))
        })?;
    // The edit is computed from the logged text, so a `.md` holding lines
    // the log lacks has to refuse before the op exists. This asks the same
    // writer the commit ends with. Its other failures surface there.
    if let Err(e @ ActionError::PageMarkdownAheadOfLog { .. }) =
        apply_page_md_with_sidecar_guarded(&ctx.workspace, &ctx.root, source)
    {
        return Err(e.into());
    }
    let hlc = HlcGenerator::new(ctx.actor);
    let text = ctx
        .commit_with(source, |ws| link_unlinked_mention(ws, &hlc, node, &meta))?
        .ok_or_else(|| {
            ApiError::new(
                codes::INVALID_ARG,
                format!("no unlinked mention of `{slug}` in block `{block}`"),
            )
        })?;
    Ok(json!({
        "id": node.to_string(),
        "page": meta,
        "source_page": page_meta(&ctx.workspace, source),
        "text": text,
    }))
}

fn find_page(ctx: &WsCtx, slug: &str) -> Result<PageMeta, ApiError> {
    let id = find_by_slug(&ctx.workspace, slug)
        .ok_or_else(|| ApiError::new(codes::PAGE_NOT_FOUND, format!("page `{slug}` not found")))?;
    page_meta(&ctx.workspace, id)
        .ok_or_else(|| ApiError::new(codes::INTERNAL, "page meta missing".to_string()))
}

/// The order every client shows (issue #142): the workspace's synced
/// choice, else this device's config default. Without it the list came
/// back in index order, today's journal near the bottom.
fn sort_for_display(ctx: &WsCtx, links: &mut [Backlink]) {
    let order = outl_actions::view_prefs::backlinks_order(&ctx.workspace)
        .unwrap_or_else(|| outl_config::load().display.backlinks_order);
    sort_backlinks(links, order.newest_first());
}

/// Block-level references — CLI path (derives the index per call).
///
/// Derived from the op log rather than walked off disk; see
/// [`crate::cmd::search::handler`] for the reasoning and the cost.
pub fn block(ctx: &WsCtx, id_str: &str) -> Result<Value, ApiError> {
    let index = outl_actions::index::derive(&ctx.workspace, &ctx.root);
    block_with_index(&index, id_str)
}

/// Variant taking a pre-built [`WorkspaceIndex`]. Used by MCP.
pub fn block_with_index(index: &WorkspaceIndex, id_str: &str) -> Result<Value, ApiError> {
    let id = block_cmd::parse_id(id_str)?;
    let refs = index.block_refs_to(id);
    Ok(json!({
        "block_id": id.to_string(),
        "references": refs
            .iter()
            .map(|r| json!({
                "source_page": r.source_slug,
                "source_block_path": r.source_block_path,
            }))
            .collect::<Vec<_>>(),
    }))
}

/// Resolve an embed (`!((…))`) — CLI path.
pub fn embed(ctx: &WsCtx, id_or_handle: &str) -> Result<Value, ApiError> {
    let index = outl_actions::index::derive(&ctx.workspace, &ctx.root);
    embed_with_index(&index, id_or_handle)
}

/// Variant taking a pre-built [`WorkspaceIndex`]. Used by MCP.
pub fn embed_with_index(index: &WorkspaceIndex, id_or_handle: &str) -> Result<Value, ApiError> {
    let entry = if id_or_handle.starts_with("blk-") {
        index.resolve_block_ref(id_or_handle)
    } else {
        let id = block_cmd::parse_id(id_or_handle)?;
        index.block_by_id(id)
    }
    .ok_or_else(|| {
        ApiError::new(
            codes::BLOCK_NOT_FOUND,
            format!("block `{id_or_handle}` not indexed"),
        )
    })?;
    Ok(json!({
        "id": entry.id.to_string(),
        "handle": entry.ref_handle,
        "page": entry.source_slug,
        "text": entry.text,
        "children": serde_json::to_value(&entry.children).map_err(ApiError::internal)?,
    }))
}

// ---------------------------------------------------------------------------
// Human formatters
// ---------------------------------------------------------------------------

fn print_page(v: &Value) {
    print_links(v, "backlinks");
}

fn print_unlinked(v: &Value) {
    print_links(v, "unlinked");
}

fn print_links(v: &Value, key: &str) {
    let slug = v
        .pointer("/page/slug")
        .and_then(Value::as_str)
        .unwrap_or("?");
    println!("{key} → {slug}");
    if let Some(links) = v.get(key).and_then(Value::as_array) {
        for link in links {
            let src = link
                .pointer("/source_page/slug")
                .and_then(Value::as_str)
                .unwrap_or("?");
            let text = link.get("block_text").and_then(Value::as_str).unwrap_or("");
            println!("  [{src}] {text}");
        }
    }
}

fn print_linked(v: &Value) {
    let id = v.get("id").and_then(Value::as_str).unwrap_or("?");
    let text = v.get("text").and_then(Value::as_str).unwrap_or("");
    println!("linked {id}");
    println!("  {text}");
}

fn print_block(v: &Value) {
    let id = v.get("block_id").and_then(Value::as_str).unwrap_or("?");
    println!("refs → {id}");
    if let Some(refs) = v.get("references").and_then(Value::as_array) {
        for r in refs {
            let page = r.get("source_page").and_then(Value::as_str).unwrap_or("?");
            println!("  [{page}]");
        }
    }
}

fn print_embed(v: &Value) {
    let id = v.get("id").and_then(Value::as_str).unwrap_or("?");
    let text = v.get("text").and_then(Value::as_str).unwrap_or("");
    println!("{id}  {text}");
    if let Some(children) = v.get("children").and_then(Value::as_array) {
        for child in children {
            print_outline_node(child, 1);
        }
    }
}
