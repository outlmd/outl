//! Static schema list returned by `tools/list`.
//!
//! Adding a tool: append a `tool_def(...)` entry here AND wire the
//! handler in `dispatch::run_tool`. Schema-only changes never need to
//! touch the dispatcher.

use serde_json::{json, Value};

use super::tool_def;

/// Every MCP tool we expose, with its JSON Schema input.
pub fn list() -> Vec<Value> {
    let mut tools = vec![
        // Page
        tool_def(
            "outl_page_get",
            "Get a page's meta and outline tree.",
            json!({
                "type": "object",
                "properties": { "slug": { "type": "string" } },
                "required": ["slug"]
            }),
        ),
        tool_def(
            "outl_page_create",
            "Create a new page (idempotent on slug). Pass `content` as a forest of `{text, children?}` to populate the page outline in a single call instead of chaining `outl_block_append`.",
            json!({
                "type": "object",
                "properties": {
                    "slug": { "type": "string" },
                    "title": { "type": "string" },
                    "icon": { "type": "string" },
                    "content": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "text": { "type": "string" },
                                "children": { "type": "array" }
                            },
                            "required": ["text"]
                        }
                    }
                },
                "required": ["slug"]
            }),
        ),
        tool_def(
            "outl_page_update",
            "Update a page's title and/or icon.",
            json!({
                "type": "object",
                "properties": {
                    "slug": { "type": "string" },
                    "title": { "type": "string" },
                    "icon": { "type": "string" }
                },
                "required": ["slug"]
            }),
        ),
        tool_def(
            "outl_page_delete",
            "Delete a page (move root to trash). Requires confirm:true.",
            json!({
                "type": "object",
                "properties": {
                    "slug": { "type": "string" },
                    "confirm": { "type": "boolean" }
                },
                "required": ["slug"]
            }),
        ),
        tool_def(
            "outl_page_list",
            "List pages, optionally filtered (`tag:foo` or `kind:journal|page`).",
            json!({
                "type": "object",
                "properties": { "filter": { "type": "string" } }
            }),
        ),
        tool_def(
            "outl_page_rename",
            "Rename a page slug and rewrite `[[old_slug]]` / `#old_slug` mentions in every block (`rewritten_refs` lists the edited blocks; namespace children are listed in `skipped_namespace_refs`, not rewritten). Fails with SLUG_CONFLICT when `new_slug` is another page, unless `merge: true`: then the page is folded into that existing page, which keeps its name, and the reply is the `outl_page_merge` report with `outcome: \"merged\"`.",
            json!({
                "type": "object",
                "properties": {
                    "old_slug": { "type": "string" },
                    "new_slug": { "type": "string" },
                    "merge": { "type": "boolean" }
                },
                "required": ["old_slug", "new_slug"]
            }),
        ),
        tool_def(
            "outl_page_merge",
            "Merge page `source` into page `target`. Requires confirm:true. Moves the source's blocks under the target, merges properties (when both pages hold a key with different values the target's value is kept and the pair is listed in `property_conflicts`), rewrites every `[[source]]` / `#source` mention to the target, keeps the source's names as aliases of the target (`aliases_added`) and moves the source to the trash. Safe to re-run: a second call reports `nothing_changed: true`.",
            json!({
                "type": "object",
                "properties": {
                    "source": { "type": "string" },
                    "target": { "type": "string" },
                    "confirm": { "type": "boolean" }
                },
                "required": ["source", "target"]
            }),
        ),
        tool_def(
            "outl_page_render",
            "Return the page rendered as clean markdown.",
            json!({
                "type": "object",
                "properties": { "slug": { "type": "string" } },
                "required": ["slug"]
            }),
        ),
        // Block
        tool_def(
            "outl_block_get",
            "Get a single block by id.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
        tool_def(
            "outl_block_append",
            "Append a new block as the last child of a page or block.",
            json!({
                "type": "object",
                "properties": {
                    "page": { "type": "string" },
                    "parent": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["text"]
            }),
        ),
        tool_def(
            "outl_block_append_tree",
            "Append a subtree as the last child of a page or block in one call. `tree` is `{text, children?: [tree, …]}` — `children` is an array of recursive tree objects, not strings. Prefer over chained `outl_block_append` for structured content.",
            json!({
                "type": "object",
                "properties": {
                    "page": { "type": "string" },
                    "parent": { "type": "string" },
                    "tree": {
                        "type": "object",
                        "properties": {
                            "text": { "type": "string" },
                            "children": { "type": "array" }
                        },
                        "required": ["text"]
                    }
                },
                "required": ["tree"]
            }),
        ),
        tool_def(
            "outl_block_insert",
            "Insert a sibling immediately after `after`.",
            json!({
                "type": "object",
                "properties": {
                    "after": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["after", "text"]
            }),
        ),
        tool_def(
            "outl_block_update",
            "Replace a block's text body.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["id", "text"]
            }),
        ),
        tool_def(
            "outl_block_move",
            "Move a block to a new parent / position.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "parent": { "type": "string" },
                    "after": { "type": "string" }
                },
                "required": ["id"]
            }),
        ),
        tool_def(
            "outl_block_delete",
            "Delete a block (move to trash). Requires confirm:true.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "confirm": { "type": "boolean" }
                },
                "required": ["id"]
            }),
        ),
        tool_def(
            "outl_block_toggle_todo",
            "Cycle the block's task state one step: None → TODO → DOING → DONE → None.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
        tool_def(
            "outl_block_tree",
            "Return the block plus its descendants.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
        // Daily / Journal
        tool_def(
            "outl_daily_today",
            "Get today's journal.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "outl_daily_get",
            "Get a journal by date (ISO, `today/yesterday/tomorrow`, or `April 22nd, 2026`).",
            json!({
                "type": "object",
                "properties": { "date": { "type": "string" } },
                "required": ["date"]
            }),
        ),
        tool_def(
            "outl_daily_append",
            "Append a block to a journal (today by default).",
            json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string" },
                    "date": { "type": "string" }
                },
                "required": ["text"]
            }),
        ),
        tool_def(
            "outl_daily_range",
            "List journals between two inclusive dates.",
            json!({
                "type": "object",
                "properties": {
                    "from": { "type": "string" },
                    "to": { "type": "string" }
                },
                "required": ["from", "to"]
            }),
        ),
        // Asset
        tool_def(
            "outl_asset_add",
            "Import a file into `assets/` and append its markdown link as a new block. `path` is a filesystem path on this machine (stdio — pass a path, not bytes). Appends to today's journal by default; pass `page` (a slug) to target a page instead. `daily` is just that default and never needs setting — sending it together with `page` is rejected as `INVALID_ARG`.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "page": { "type": "string" },
                    "daily": { "type": "boolean" }
                },
                "required": ["path"]
            }),
        ),
        // Search / Query
        tool_def(
            "outl_search",
            "Search blocks and/or pages. Words match in any order, ignoring case: \
             in block text, and in page title, slug or alias. A blank query is an error.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "in": { "type": "string", "enum": ["blocks", "pages", "all"] },
                    "limit": { "type": "integer" }
                },
                "required": ["query"]
            }),
        ),
        tool_def(
            "outl_query",
            "Structured filter over pages (tag, property, date range, kind). \
             Every filter has a `not_` counterpart that excludes exactly what it would have matched. \
             At least one filter is required; use `outl_page_list` to list every page.",
            json!({
                "type": "object",
                "properties": {
                    "tag": {
                        "description": "Page's subtree mentions `#<tag>`. Matched exactly and \
                                        case-sensitively: `ops/deploy` is a different tag from `ops`.",
                        "type": "string"
                    },
                    "not_tags": {
                        "description": "Exclude pages whose subtree mentions any of these tags. \
                                        Same exact, case-sensitive match as `tag`.",
                        // A bare string is accepted as a one-element list, and the
                        // schema has to say so or a validating client rejects the
                        // shorthand the docs promise before the server ever sees it.
                        "anyOf": [
                            { "type": "string" },
                            { "type": "array", "items": { "type": "string" } }
                        ]
                    },
                    "priority": { "type": "string" },
                    "not_priority": {
                        "description": "Exclude pages whose `priority::` matches this value.",
                        "type": "string"
                    },
                    "since": { "type": "string" },
                    "not_since": {
                        "description": "Exclude what `since` would keep — dated pages on or after \
                                        the cutoff, and undated pages with them. Read as `!since`.",
                        "type": "string"
                    },
                    "kind": { "type": "string", "enum": ["page", "journal"] },
                    "not_kind": {
                        "description": "Exclude this page kind.",
                        "type": "string",
                        "enum": ["page", "journal"]
                    },
                    "props": {
                        "description": "Require each property: `key=value`, or `key` for any value. \
                                        Reads the page's own property, case-sensitively.",
                        "anyOf": [
                            { "type": "string" },
                            { "type": "array", "items": { "type": "string" } }
                        ]
                    },
                    "not_props": {
                        "description": "Exclude pages matching any of these: `key=value`, or `key` \
                                        for any value. Same page-level, case-sensitive match as `props`.",
                        "anyOf": [
                            { "type": "string" },
                            { "type": "array", "items": { "type": "string" } }
                        ]
                    },
                    "raw": {
                        "description": "Reserved for the query DSL; currently rejected with INVALID_ARG.",
                        "type": "string"
                    }
                }
            }),
        ),
        // Trash — invariant 6 keeps every delete in the log; these are
        // the two tools that let an agent act on that. Restoring a page
        // is deliberately not offered: see `outl_actions::trash`.
        tool_def(
            "outl_trash_list",
            "Deleted blocks still in the trash, with whether each can be restored.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "outl_trash_restore",
            "Put a deleted block back under the parent it was deleted from.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
        // Backlinks / Refs
        tool_def(
            "outl_backlinks",
            "Pages and blocks that mention `[[<slug>]]`.",
            json!({
                "type": "object",
                "properties": { "slug": { "type": "string" } },
                "required": ["slug"]
            }),
        ),
        tool_def(
            "outl_block_refs",
            "Blocks that cite `((blk-XXXXXX))`.",
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            }),
        ),
        tool_def(
            "outl_block_embed",
            "Resolve `!((…))` recursively (source block + children).",
            json!({
                "type": "object",
                "properties": { "id_or_handle": { "type": "string" } },
                "required": ["id_or_handle"]
            }),
        ),
        // Tag
        tool_def(
            "outl_tag_list",
            "List every tag in the workspace with usage counts.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "outl_tag_pages",
            "Pages that mention `#<tag>` somewhere in their subtree.",
            json!({
                "type": "object",
                "properties": { "tag": { "type": "string" } },
                "required": ["tag"]
            }),
        ),
        // Page properties
        tool_def(
            "outl_page_prop_set",
            "Set a page-level `key:: value` property. An empty or whitespace-only value removes the key.",
            json!({
                "type": "object",
                "properties": {
                    "page": { "type": "string" },
                    "key": { "type": "string" },
                    "value": { "type": "string" }
                },
                "required": ["page", "key", "value"]
            }),
        ),
        tool_def(
            "outl_page_prop_get",
            "Read a page property by key.",
            json!({
                "type": "object",
                "properties": {
                    "page": { "type": "string" },
                    "key": { "type": "string" }
                },
                "required": ["page", "key"]
            }),
        ),
        tool_def(
            "outl_page_prop_list",
            "List every property on a page.",
            json!({
                "type": "object",
                "properties": { "page": { "type": "string" } },
                "required": ["page"]
            }),
        ),
        tool_def(
            "outl_page_prop_delete",
            "Remove a page property. Writes SetProp with no value, so the key leaves the tree and the .md.",
            json!({
                "type": "object",
                "properties": {
                    "page": { "type": "string" },
                    "key": { "type": "string" }
                },
                "required": ["page", "key"]
            }),
        ),
        // Export
        tool_def(
            "outl_export_hugo",
            "Render a page as a Hugo Markdown file.",
            json!({
                "type": "object",
                "properties": {
                    "slug": { "type": "string" },
                    "out_dir": { "type": "string" }
                },
                "required": ["slug", "out_dir"]
            }),
        ),
        tool_def(
            "outl_export_md",
            "Return the page as clean markdown.",
            json!({
                "type": "object",
                "properties": { "slug": { "type": "string" } },
                "required": ["slug"]
            }),
        ),
        tool_def(
            "outl_export_json",
            "Return the page's AST + sidecar as JSON.",
            json!({
                "type": "object",
                "properties": { "slug": { "type": "string" } },
                "required": ["slug"]
            }),
        ),
        // Batch
        tool_def(
            "outl_batch",
            "Apply write ops in one session (stops on first error, reports `failed_at` + `applied`). Use for multi-step authoring so each op skips a round-trip. `op` is one of: page_create, page_update, page_delete, page_rename (accepts `merge`), page_merge (needs `confirm: true`), block_append, block_append_tree, block_insert, block_update, block_move, block_delete, block_toggle_todo, daily_append, page_prop_set, page_prop_delete; each op's `args` mirror the matching `outl_<op>` tool.",
            json!({
                "type": "object",
                "properties": {
                    "ops": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": { "type": "string" },
                                "args": { "type": "object" }
                            },
                            "required": ["op"]
                        }
                    }
                },
                "required": ["ops"]
            }),
        ),
        // Workspace
        tool_def(
            "outl_workspace_info",
            "Workspace summary: path, actor, counts, ops.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "outl_workspace_doctor",
            "Run integrity checks (op log, sidecars, block refs, lock). Returns a structured report.",
            json!({ "type": "object", "properties": {} }),
        ),
        // Templates
        tool_def(
            "outl_template_list",
            "List every template in the workspace (pages with a non-empty `template::` property).",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "outl_template_apply",
            "Instantiate a structural template under a target block. Deep-copies the template page's subtree with built-in variable substitution (`{{date}}`, `{{today}}`, `{{page}}`, `{{time}}`).",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "page": { "type": "string" },
                    "block": { "type": "string" }
                },
                "required": ["name", "page"]
            }),
        ),
        tool_def(
            "outl_template_resolve",
            "Resolve a callable template — returns its code block language, source, and declared params.",
            json!({
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"]
            }),
        ),
        tool_def(
            "outl_template_run",
            "Execute a callable template: injects params, runs its code block, and writes the `> **result:**` subtree under the anchor block. `block` must belong to `page`.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "page": { "type": "string" },
                    "block": { "type": "string" },
                    "params": {
                        "type": "object",
                        "additionalProperties": { "type": "string" }
                    }
                },
                "required": ["name", "page", "block"]
            }),
        ),
    ];
    tools.extend(super::block_prop_schema::defs());
    tools
}

#[cfg(test)]
mod tests {
    use super::list;

    /// No tool declares an `outputSchema`. Under the MCP spec a tool
    /// with one must return a conforming `structuredContent` on every
    /// success, which is exactly the duplicate RFC 0276 removed from
    /// the success path. Adding a schema here means superseding that
    /// RFC, not deleting this assertion.
    #[test]
    fn no_tool_declares_an_output_schema() {
        for tool in list() {
            assert!(
                tool.get("outputSchema").is_none(),
                "{} declares an outputSchema; see docs/rfcs/0276-mcp-content-only-replies.md",
                tool["name"]
            );
        }
    }
}
