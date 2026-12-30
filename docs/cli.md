# CLI

outl ships one binary — `outl` — that does everything a workspace needs from outside the TUI: scripts, cron jobs, CI, editor integrations, and LLM agents.
This document is the surface contract.

**Where to start**

| You are | Read |
|---|---|
| Trying the command line for the first time | [Quick start](cli-quickstart.md) |
| Automating something (cron, hotkeys, CI, publishing) | [CLI recipes](cli-recipes.md) |
| Looking at an error or an odd result | [Troubleshooting the CLI](cli-troubleshooting.md) |
| Wiring outl into Claude Desktop, Claude Code or Cursor | [MCP server](mcp.md) |
| Looking up a flag | this page |

The CLI and the MCP server share the same handlers, so this page stays the source of truth for what each command does.

## Before you run anything

### Which workspace a command uses

First match wins:

1. A path after the subcommand, for commands that take one (`outl doctor ~/notes`, `outl serve ~/notes`).
2. The global `-w <DIR>` / `--workspace <DIR>`.
3. `[workspace] last` in `~/.config/outl/config.toml`.
   The desktop app writes it whenever you open a workspace.
4. The current directory.

Rule 3 sits above rule 4, so after you have used the desktop app, `cd ~/other && outl page list` reads the app's workspace, not `~/other`.
A `last` that points at a folder which no longer exists is skipped.
Pass `-w` in scripts and when it matters, and confirm with `outl -w <DIR> workspace info`, whose first line is the root it resolved.
Commands that operate on a workspace and find no `.outl/` folder fail with `NO_WORKSPACE`.
`outl init` is the exception: it never guesses, and refuses to run without an explicit path.

### Global flags

Every subcommand accepts these.

| Flag | What it does |
|---|---|
| `-w, --workspace <DIR>` | Workspace to operate on (order above). |
| `--theme <PRESET>` | Theme preset for the TUI, for this run only. Overrides `[theme] preset`. List them with `outl theme list`. |
| `-v` / `-vv` | Log at `DEBUG` / `TRACE` on stderr. The default is `INFO`. |
| `--json` | Per-command, not global: machine output as one [envelope](#json-envelope). |
| `-V, --version` / `-h, --help` | What they say. `outl <command> --help` is always the exact usage. |

### Environment

| Variable | Effect |
|---|---|
| `OUTL_DEVICE_DIR` | Moves this process onto a separate device identity (actor bindings, sync node id, backups). For tests and sandboxes. With P2P sync on, setting it prints a warning, because peers paired with your real identity see this process as offline. [Device store](device-store.md). |
| `XDG_CONFIG_HOME` | Where `~/.config/outl/` lives when `OUTL_DEVICE_DIR` is unset. |
| `OUTL_CONFIG_MANAGED` | `1` makes every client skip rewriting `config.toml`, as `managed = true` does. [Configuration](config.md). |

The CLI does **not** read `RUST_LOG`.
Use `-v`.
Config keys and file locations: [Configuration](config.md).

### Block ids

Block commands take the 26-character id the CLI printed when it created or listed the block (`01M897WPZV1ZMEX2C9XXRC6H60`), written `<id>` in the tables below.
`outl search`, `block tree` and `trash list` print ids you can copy.
The six-character handle in `((blk-evy6my))` is what appears in markdown and in `search` output, and only `outl backlinks embed` accepts it as an argument.
Anything else given a handle fails with `INVALID_BLOCK_ID`.

## The bet — one binary, one surface

Knowledge bases get integrated everywhere: editors, shell scripts, LLM agents, automation.
The wrong move is to grow a separate API per host (REST for one, MCP for another, library for a third).
Each new client doubles the surface and drifts.

outl's bet: **everything reachable from outside the TUI is reachable through the `outl` binary**, with a stable JSON envelope.
Other protocols (MCP today, anything that comes next) are thin shims that shell out to the same commands.
There is one place where logic lives, and that place is `outl-actions`.

## The stack

```text
┌────────────────────────────────────────────────────────────┐
│ Hosts                                                       │
│   shell · cron · CI · editors · Claude Code · Claude Desktop│
└────────────────────────────────────────────────────────────┘
                  │                            │
                  │ subprocess                 │ MCP / stdio
                  ▼                            ▼
┌──────────────────────────────┐  ┌──────────────────────────┐
│ outl <subcommand>            │  │ outl mcp serve           │
│  page · block · daily ·      │  │ (thin shim, declares     │
│  search · query · export …   │  │  tools, calls into the   │
│                              │  │  same handlers below)    │
└──────────────────────────────┘  └──────────────────────────┘
                  │                            │
                  └──────────────┬─────────────┘
                                 ▼
┌────────────────────────────────────────────────────────────┐
│ outl-actions                                                          │
│   block · tree · todo · journal · page · backlinks · sync · template   │
└────────────────────────────────────────────────────────────┘
```

The MCP server is a subcommand of the same binary.
There is no `outl-mcp` crate, no separate distribution, no parallel logic.
A new feature lands once: as a function in `outl-actions`, exposed by one subcommand and one tool, sharing the same handler.

## JSON envelope

Every command that produces machine output emits the same shape so downstream consumers (jq, LLMs, scripts) cache one parser.

Success:

```json
{
  "ok": true,
  "data": { "...": "command-specific payload" },
  "error": null
}
```

Failure:

```json
{
  "ok": false,
  "data": null,
  "error": {
    "code": "PAGE_NOT_FOUND",
    "message": "page 'foo' does not exist"
  }
}
```

`error.data` is present only for a handful of codes that carry more than a message — today, `PAGE_MARKDOWN_AHEAD_OF_LOG` (root `CLAUDE.md` invariant 8, RFC 0255): a page write refused because its `.md` holds content the op log never recorded.
`error.data` then carries `{ path, lines, sample, recovery_command }` so a script or an MCP-driven agent can act on the refusal — name the page, know how many lines are at risk, and run the fix — instead of parsing `error.message`.
Every other error code omits `data` entirely rather than sending `null`, so the envelope shape existing consumers already parse doesn't change.

Error codes are stable strings.
The whole list, with what each one means and what to do next, is in [Troubleshooting the CLI](cli-troubleshooting.md#error-codes).
Exit codes follow:

| Code | Meaning                                       |
|------|-----------------------------------------------|
| 0    | Success                                       |
| 1    | User error (bad input, not found, conflict)   |
| 2    | Internal error (bug, broken invariant, panic), or a command line the parser rejected (unknown flag, missing argument) |
| 3    | Nothing was done, and that is not a failure    |

Exit 3 exists for `outl sync`, which can legitimately do nothing: another process on this device holds the sync endpoint (or the endpoint lease could not be claimed at all), P2P is off, or no device is paired.
A script can then tell "I flushed" from "someone else will" without reading either as an error.

Add `--json` to any command to force JSON.
Without the flag, output is human-readable (tables, colored).
MCP tools return the same data, projected for an LLM consumer rather than a script.
A **success** reply is content-only: `content[].text` carries the payload as compact JSON, or — for the two markdown-first tools (`outl_export_md`, `outl_page_render`) — the raw `.md` string.
Those two flatten because their payload is `{slug, md}` and you supplied the slug.
The journal reads (`outl_daily_today`, `outl_daily_get`) stay JSON on purpose: their `outline` carries the block ids, a rendered `.md` has none, and `outl_block_update` / `_move` / `_delete` / `_toggle_todo` all need one.
There is no `structuredContent` on success — the text already carries the full payload as JSON, so an envelope around it is a duplicate.
The MCP copy also drops fields only a GUI renderer reads (an outline node's `tokens` and `table`, and default-valued `collapsed` / `todo` / empty `properties`); the CLI's own `--json` output keeps them.
That pruning applies only to outline nodes carrying an `id`, so `outl_export_json`'s parser AST comes back exactly as the parser produced it.
An **error** reply is the deliberate exception: it sets `isError: true` and keeps `structuredContent: { ok: false, error }`.
That lets a caller read `error.data` — e.g. `PAGE_MARKDOWN_AHEAD_OF_LOG`'s `path` / `lines` / `sample` / `recovery_command` — instead of parsing prose.

## Commands by domain

The CLI column is what you type at the terminal.
The MCP tool column is the name Claude Desktop (or any MCP host) sees.

### Page

| CLI                                                            | MCP tool             |
|----------------------------------------------------------------|----------------------|
| `outl page get <slug> [--json]`                                | `outl_page_get`      |
| `outl page create <slug> --title=… [--icon=…] [--content=<JSON\|->] [--slugify]` | `outl_page_create`   |
| `outl page update <slug> [--title=…] [--icon=…]`               | `outl_page_update`   |
| `outl page delete <slug> [--confirm]`                          | `outl_page_delete`   |
| `outl page list [--filter=tag:foo] [--json]`                   | `outl_page_list`     |
| `outl page rename <old-slug> <new-slug> [--merge]`             | `outl_page_rename`   |
| `outl page merge <source> <target> --confirm`                  | `outl_page_merge`    |
| `outl page render <slug>`                                      | `outl_page_render`   |
| `outl page history <slug> [--limit=N] [--json]`                 | —                    |

`page get` returns page meta plus the outline tree.
`page list --filter` takes `tag:<name>` or `kind:journal` / `kind:page`.
A `tag:` filter matches a page tagged by its `tags::` property as well as one with `#tag` in a block ([Tags](#tags--properties)).
**`<slug>` is the file name under `pages/`, and the page's identity.**
Every command that names a page takes the slug, not the title: `outl page list` prints both, side by side.
`page create "My New Page"` uses that text literally as the slug (`pages/My New Page.md`), so pass `--slugify` when you are typing a name.
`page render` returns the projected `.md` string (clean, no sidecar fields).
`page update --title` writes the `title::` page property, the same one `page rename` writes, so the new title shows in the page meta and in the `.md`.
A blank or whitespace-only title fails with `INVALID_ARG`, and nothing in the call is applied.
`page rename` updates the `page-slug` property, renames the on-disk `.md`/`.outl`, and rewrites every mention of the page so it names the new one.
That covers `[[old]]`, `[[@old]]` for a person page, and `#old`, written as one edit per block in the same op-log batch.
Code spans, fenced code, link text and urls, block refs, and names that only contain the old slug are left alone.
A page keeps its blocks and its id.

The output carries:

- `rewritten_refs`: the ids of the blocks whose text was edited.
- `skipped_namespace_refs`: mentions of a sub-page (`[[old/child]]`), which are reported and not rewritten, because that sub-page is not being renamed.
- `touched_pages`: every page that was re-projected, the renamed one included.
- `affected_refs`: blocks that still name the old slug after the rewrite, so the caller can decide what to do with them.

Properties are not rewritten: a page ref inside a `key:: value` stays as written.

The reply carries `"outcome": "renamed"`.
A new slug that another page already owns fails with `SLUG_CONFLICT`, and the message names `--merge` (`merge: true` over MCP and in a batch op) and `outl page merge`.
Nothing is written.
A journal cannot be renamed, because its slug is its date.

With `--merge`, a new slug that another page owns folds the renamed page into that page instead of failing.
The existing page keeps its name and its title, and a title given to the rename has nowhere to go.
The reply is the merge reply described below, with `"outcome": "merged"`.
`--merge` on a free slug is an ordinary rename.

#### Merging pages

```sh
outl page merge alpha beta --confirm
outl page merge alpha beta --yes --json
outl page rename alpha beta --merge
```

`page merge <source> <target>` folds the source page into the target, in one op-log batch:

1. Every top-level block of the source moves under the target, after the target's own children, with ids and subtrees intact (nothing is copied).
2. Page properties merge onto the target.
   `alias` and `tags` are unions, and a property the target lacks is copied.
   When both pages hold a property with different values, **the target wins** and the dropped value is reported, so nothing is lost silently.
   The source's identity keys (its slug and title) never reach the target.
3. The source's slug and title become aliases of the target, so a `[[source]]` typed later still lands on the merged page.
4. Every mention of the source (`[[source]]`, `[[@source]]` for a person page, `#source`) is rewritten to name the target, by the same rewriter `page rename` uses.
   Code spans, fenced code, link text and urls, block refs and names that only contain the slug are left alone.
5. The source moves to the trash.

`--confirm` is required, the same way it is for `page delete`: without it the command fails with `CONFIRM_REQUIRED` and writes nothing.
`--yes` is a visible alias of `--confirm`.
The MCP tool and the batch op take `confirm: true`.

There is no `--dry-run`.
`merge_pages` applies its ops to the workspace inside one batch and has no preview path, so a preview would be a second implementation of the merge, and the two would drift.
Read both pages with `page get` before running it.

The reply is the merge report, with `rewritten_blocks` spelled `rewritten_refs` to match `page rename`:

```json
{
  "outcome": "merged",
  "nothing_changed": false,
  "source": { "slug": "alpha", "title": "Alpha", "...": "..." },
  "target": { "slug": "beta", "title": "Beta", "...": "..." },
  "moved_blocks": 3,
  "moved_block_ids": ["blk-…", "blk-…", "blk-…"],
  "rewritten_refs": ["blk-…"],
  "property_conflicts": [{ "key": "status", "kept": "active", "dropped": "draft" }],
  "properties_written": ["alias"],
  "aliases_added": ["alpha", "Alpha"],
  "skipped_namespace_refs": [{ "block_id": "blk-…", "name": "alpha/child" }],
  "source_deleted": true,
  "already_merged": false,
  "touched_pages": ["beta"]
}
```

- `property_conflicts`: one entry per property both pages held with different values.
  `kept` is the target's value, `dropped` the source's.
  The human output lists each as `key: kept X, dropped Y`.
- `skipped_namespace_refs`: mentions of a sub-page (`[[alpha/child]]`, `#alpha/child`), reported and not rewritten, because that sub-page is not being merged.
- `touched_pages`: every page that was re-projected.
  The source is never in it: its `.md` and sidecar are removed last, and only once the target's own projection succeeded, so a failed write never costs the only `.md` that still holds the blocks.

Running the same merge again is safe.
The source may already be in the trash, so a re-run moves any block that reached it late (a peer that appended before the merge arrived) and otherwise reports `"nothing_changed": true` and changes nothing.

Errors:

| Code | When |
|------|------|
| `CONFIRM_REQUIRED` | `--confirm` (or `confirm: true`) is missing |
| `PAGE_NOT_FOUND` | the source (a trashed one is accepted) or the target does not exist, or the target is in the trash |
| `INVALID_ARG` | the source is a journal (a day is identified by its date), or source and target are the same page |
| `SLUG_CONFLICT` | `page rename` without `--merge` onto a slug another page owns |

A journal as the *target* is allowed.

What a merge does not undo: the source stays in the trash under its own slug (a trashed page root cannot be restored), the moved blocks stay under the target, and the rewritten links and added aliases stay.
Property values and fenced code that name the source are not rewritten either.
The full list is in [RFC 0557](rfcs/0557-page-merge-and-rename.md#the-opposite-direction) and its known limits.

`page create --content` accepts a forest of `[{text, children?}, ...]` (or a single `{text, children?}` for ergonomics) so a brand-new page lands with its full outline in one op-log session instead of a chain of `block append` calls.
Pass `--content -` to read the JSON from stdin.
The returned `content` array mirrors the input and carries the freshly minted block ids, so the caller can keep referencing them in follow-ups.

`page create --slugify` treats the positional argument as a human name and derives the slug from it through the shared `outl_md::slugify` rule (NFC, lowercase, fold Latin accents, keep any other letter or digit so `[[你好]]` is `pages/你好.md`, everything else → `-`, collapse + trim, cap at `MAX_SLUG_BYTES` with a digest suffix).
It is opt-in and idempotent on an already-clean slug, so the default path — and the `outl_page_create` MCP tool — stay literal, keeping hierarchical slugs like `ai-agent/learning` verbatim.
The flag exists so external clients (the Raycast extension's "New Page") can ask the user for a name only and let the one owner of the rule generate the slug, instead of re-implementing slugify.

### Block

| CLI                                                            | MCP tool                |
|----------------------------------------------------------------|-------------------------|
| `outl block get <id> [--json]`                                 | `outl_block_get`        |
| `outl block append --page=<slug> --text=… [--parent=<id>]`     | `outl_block_append`     |
| `outl block append-tree --page=… --tree=<JSON\|->`              | `outl_block_append_tree`|
| `outl block insert --after=<id> --text=…`                      | `outl_block_insert`     |
| `outl block update <id> --text=…`                              | `outl_block_update`     |
| `outl block move <id> [--parent=<id>] [--after=<id>]`          | `outl_block_move`       |
| `outl block delete <id> [--confirm]`                           | `outl_block_delete`     |
| `outl block toggle-todo <id>`                                  | `outl_block_toggle_todo`|
| `outl block tree <id> [--json]`                                | `outl_block_tree`       |
| `outl block history <id> [--limit=N] [--json]`                 | —                       |

`block append` needs `--page=<slug>` or `--parent=<id>`, never both.
`block update` replaces the whole text, so a block that was `TODO ship it` becomes an ordinary block unless the new text starts with `TODO` too.
`block move` is the one user-visible name for `Op::Move`.
Cycle detection still applies: a move that would create a cycle returns `{ "code": "CYCLE_REJECTED" }` and the op still goes into the log (see [docs/crdt.md](crdt.md)).
`block toggle-todo` walks `None → TODO → DOING → DONE → None`, same as `outl_actions::cycle_todo`.
One call is one step, so reaching `DONE` from an unmarked block takes three.

`block append-tree` writes a root block plus its recursive children in one op-log session.
`--tree` accepts the JSON shape `{"text": "...", "children": [{"text": "...", "children": [...]}]}`, or `--tree -` to read the JSON from stdin.
The response mirrors the input shape with `id` at every node so the caller can map back to anything they wrote.
Prefer this over chained `outl block append` calls when authoring structured content from a script or agent.

### Daily / Journal

| CLI                                                | MCP tool             |
|----------------------------------------------------|----------------------|
| `outl daily today [--json]`                        | `outl_daily_today`   |
| `outl daily get <date> [--json]`                   | `outl_daily_get`     |
| `outl daily append --text=… [--date=…]`            | `outl_daily_append`  |
| `outl daily range --from=… --to=… [--json]`        | `outl_daily_range`   |

`<date>` accepts ISO (`2026-05-31`) and natural (`"April 22nd, 2026"`, `"yesterday"`, `"tomorrow"`).
Range is inclusive on both sides and emits one entry per day in the interval — days that have no materialised journal come back as `{ exists: false }` placeholders so the caller can spot gaps.

### Capture

| CLI                                   | MCP tool |
|---------------------------------------|----------|
| `outl capture <text>` (`-` = stdin)   | —        |
| `outl capture --read <url>`           | —        |
| `outl capture --list`                 | —        |

Drops one line into the workspace's capture inbox (`<root>/.outl/captures/`) **without opening the workspace**.
It becomes a block at the end of the journal for the day it was captured the next time a client is open — the desktop and phone apps drain on launch and on every return to the foreground, the TUI drains at launch.
RFC 0363 owns the design; [`client-outside-the-app.md` → Capturing from outside the app](client-outside-the-app.md#capturing-from-outside-the-app) is the user-facing half.

This is the entry point for every scriptable capture gesture: a macOS Service or Shortcut, Raycast, Alfred, a hotkey daemon, a shell alias.

```bash
outl capture "ring the dentist"
pbpaste | outl capture -          # whatever's on the clipboard, as one block
outl capture --read https://example.com/post   # a link to read later
outl capture --list               # what's still waiting
```

`--read <url>` saves a link instead of a line (it conflicts with the positional text and with `--list`).
Only `http` and `https` links are accepted: `ftp://`, `file:` and the like fail with `INVALID_ARG` and nothing is written.
The record carries `kind: read-later` and `url`, and its `text` is the URL itself, so a client that does not fetch links lands it as an ordinary journal line.
`--list` shows each waiting capture's `kind` (`line` or `read-later`) and `url`.

**`outl capture` vs `outl daily append`** — they are not the same command with different spellings:

| | `outl capture` | `outl daily append` |
|---|---|---|
| Writes | one small file | ops, straight into the op log |
| Workspace boot | none | yes — seconds on a large graph |
| Synced when the command exits | no | yes |
| With a GUI client running | lands under *its* actor | falls back to an ephemeral actor, leaving a fresh `ops-<ulid>.jsonl` per call |
| Text shape | collapsed to one line | kept as given |

Reach for `append` when you want the line durable and syncing before the process exits, and for `capture` when the cost of a boot per line is the thing you are avoiding.
No MCP tool: an MCP server has the workspace open already, so `outl_daily_append` is strictly better there.

### Asset

| CLI                                                         | MCP tool          |
|-------------------------------------------------------------|-------------------|
| `outl asset add <file> [--page=<slug>] [--daily] [--json]`  | `outl_asset_add`  |

Copies `<file>` into `<workspace>/assets/<hash>.<ext>` (content-addressed, so re-importing identical bytes is idempotent) and appends its markdown link as a new block.
The link is `[name](assets/<hash>.<ext>)` for a document, `![name](…)` for an image.
Target defaults to today's journal (`--daily`); pass `--page=<slug>` to append to an existing page instead — `--page` and `--daily` are mutually exclusive (`INVALID_ARG`), and an unknown slug returns `PAGE_NOT_FOUND`.
A file over `[assets] max_bytes` in `config.toml` (default 100 MiB, `0` = unbounded) is rejected before the copy with `INVALID_ARG`.
The MCP tool takes the file as a `path` argument (MCP is stdio — it receives a filesystem path, not bytes) plus optional `page` / `daily`.
Only the link enters the op log; the asset's bytes are a plain blob replicated alongside the `.md` projections, never through the CRDT.

### Search / Query

| CLI                                                              | MCP tool          |
|------------------------------------------------------------------|-------------------|
| `outl search "<query>" [--in=blocks\|pages\|all] [--limit=N] [--json]` | `outl_search`     |
| `outl query [--tag=foo] [--not-tag=bar]… [--priority=p1] [--not-priority=p2] [--prop=k[=v]]… [--not-prop=k[=v]]… [--since=7d] [--not-since=7d] [--kind=page\|journal] [--not-kind=…] [--json]` | `outl_query` |

`search` is full-text: every word has to match, in any order, ignoring case (`terma termc` finds "TermA TermB TermC").
Blocks rank the full phrase first, then scattered words.
`--in pages` matches the title, the slug and the aliases, not only a title prefix, and ranks exact, then prefix, then contains, then scattered, with the title breaking ties.
A blank query is an `INVALID_ARG` error ("query is empty"), not an empty result.
`--in` defaults to `all`, and `--limit` (default 50) caps hits **per category**, so `--in all` can return up to 100.
Each block hit carries its page, its full id and the `blk-` handle, which is what you paste into `((…))` to reference it.
`query` is the structured filter (tag, property, date range, kind).

**Every filter has a negative**, and each is the exact complement of its positive, so `--tag=x --not-tag=x` returns nothing (pinned by `query_every_filter_and_its_negation_return_nothing`).
`--not-tag` and `--not-prop` are repeatable; all of them AND against everything else.
`--not-since` is the one that reads oddly and is honest about it: `--since=7d` keeps dated pages on or after the cutoff *and* every undated page, so its complement drops both. Read it as `!--since`, not as "older than".
A property filter takes `key=value` or a bare `key` for "carries this property at all"; `key=` with nothing after it is rejected rather than read as a wildcard, because `--not-prop status=` meaning "drop every page with a status" is not what anyone typed it for.
The MCP tool spells the two as the arrays `not_tags` / `not_props` (a bare string works as a one-element list).

**`outl query` filters pages; the ` ```query ` fence filters blocks** ([`query.md`](query.md)), and the fence skips blocks on template pages unless it says `templates: include`.
They share a name and not a matcher, in three ways worth knowing before you trust a negative:

- `--tag=ops` matches a page whose `tags::` property names `ops`, or whose blocks mention `#ops`, **exactly and case-sensitively** — `#ops/deploy` and `#Ops` are different tags. The fence's `tag: ops` matches both. A leading `#` is accepted on either (`--tag '#ops'`). The fence reads blocks only, so it does not see a page's `tags::` property.
- A property filter reads the page's **own** `key::` property, not properties on blocks inside it, and compares key and value case-sensitively. The fence's `prop:` reads block properties and folds case.
- The separator is `key=value` here and `key: value` in a fence. Passing the fence spelling (`--not-prop "status: done"`) is rejected rather than read as a key nothing carries.

`search` and `backlinks` answer from the **op log**, not by reading `pages/` and `journals/`.
Practical consequence: a line that exists in a `.md` but in no op is not found.
That happens when a file was edited outside outl and no reconcile has run yet, or when the page is in the state `outl doctor` reports as ahead of the log — `outl reconcile --ahead-of-log` is what turns that content into ops.
In exchange, a block the log holds stays findable even while its sidecar is stale, which the previous disk-walking implementation could not promise: it dropped every block after the first one whose hash disagreed.
The `--raw='…'` flag is reserved for the not-yet-implemented query DSL and currently rejects with `INVALID_ARG` — when the DSL lands it folds into the same `outl_query` tool, not a new one.

### Trash

| CLI                             | MCP tool              |
|---------------------------------|-----------------------|
| `outl trash list [--json]`      | `outl_trash_list`     |
| `outl trash restore <id>`       | `outl_trash_restore`  |

Delete is `Move(node, TRASH_ROOT)` ([invariant 6](../CLAUDE.md#critical-invariants-never-violate)), so nothing is ever physically removed.
These two commands are how you read that back.

`trash list` names every top-level deletion with a preview, how many blocks ride along under it, when it was deleted (`deleted_at_ms`, JSON only) and whether it can be restored.
`deleted_at_ms` is a wall clock from the device that did the deleting, so render it and do not sort on it — the listing's own order is stable and cannot depend on a peer's clock.
`trash restore` puts a block back **as the last child** of the parent it was deleted from, not in the slot it used to hold — `Move.old_position` is the originating replica's local derivation for `undo_op` and is not authoritative to a reader of the log, the same caveat that applies to `old_parent`.

Each refusal has its own code, so an agent can tell them apart without reading prose:

| Code                          | When                                                           |
|-------------------------------|----------------------------------------------------------------|
| `TRASH_PARENT_TRASHED`        | the block it was deleted from is in the trash too — restore that one first, the message names it |
| `TRASH_PAGE_UNSUPPORTED`      | the id is a deleted **page**, which needs a re-projected `.md` and usually collides with a live slug; `outl block tree <id>` still shows the content |
| `NOT_TRASHED`                 | the block is not in the trash, so there is nothing to undo     |
| `TRASH_PARENT_MISSING`        | the folded parent is not in the tree at all — run `outl doctor` ([#301](https://github.com/outlmd/outl/issues/301)) |
| `TRASH_ORIGIN_UNKNOWN`        | the block is in the trash and the log's answer about where it came from does not resolve here: no move placed it, its ops would not read, or the parent it names is unreachable |
| `TRASH_ORIGIN_INSIDE_SUBTREE` | the block it was deleted from has since **moved inside** the subtree being restored, so that landing would be a cycle. `outl block move <parent-id> --parent <live-block-id>` first — a trashed node is a legal source |

**A refusal's *diagnosis* is the same on every surface; its *way out* is not.**
`outl trash list` / `outl trash restore` and the two MCP tools name a command, because a one-shot call has no listing to come back to.
The TUI overlay and the desktop panel carry the way out on the row instead, re-listing after a failed restore, and a surface that genuinely cannot act says so rather than printing a step it cannot perform — a phone has no `outl` binary, and no outline can reach a block that sits inside the deletion being restored ([invariant 2](../CLAUDE.md#critical-invariants-never-violate) keeps block ids off those surfaces).
`outl_actions::refusal::Remedy` is the one owner of that per-surface answer.

**Nothing ever leaves the trash on its own, and there is no way to empty it.**
That is deliberate rather than unfinished: emptying is the one operation here that actually destroys, so it belongs with op-log compaction ([#110](https://github.com/outlmd/outl/issues/110)) rather than as an `rm`.
Until that lands, retention is unbounded and there is no user action that changes it.
A workspace's trash therefore only grows; `outl doctor` reports its size.

Per-client reach is recorded as `Capability::Trash` in [docs/client-parity.md](client-parity.md).

### Backlinks / Refs

| CLI                                | MCP tool              |
|------------------------------------|-----------------------|
| `outl backlinks page <slug> [--json]`             | `outl_backlinks`   |
| `outl backlinks page <slug> --unlinked [--json]`  | none               |
| `outl backlinks page <slug> --link <block-id> [--json]` | none         |
| `outl backlinks block <id> [--json]`              | `outl_block_refs`  |
| `outl backlinks embed <id\|blk-handle> [--json]`  | `outl_block_embed` |

`--unlinked` lists the blocks that name the page in plain text, under `data.unlinked`; each row has the shape of a backlink plus `matched`, the mention as written.
`--link` turns the first such mention in one block into a `[[link]]` and returns `id`, `page`, `source_page` and the new `text`.
The two flags cannot be combined.
What counts as a mention, and a worked example: [CLI recipes](cli-recipes.md#link-the-places-that-name-a-page-without-linking-it).

`block embed` resolves `!((blk-XXX))` recursively, returning the source block plus children — the same expansion the TUI does inline.

### Tags / Properties

`tag list` and `tag pages` count a page's `tags::` property as well as `#tag` in its blocks.
A page with `tags:: #work [[Side Project]], notes` is listed under `work`, `Side Project` and `notes`, with no `#tag` in any block.
The match is exact and case-sensitive, and a `#tag` inside a property value elsewhere (`color:: #ff0000`) is not a tag.

| CLI                                              | MCP tool             |
|--------------------------------------------------|----------------------|
| `outl tag list [--json]`                         | `outl_tag_list`      |
| `outl tag pages <tag> [--json]`                  | `outl_tag_pages`     |
| `outl page prop set <page> <key>=<value>`        | `outl_page_prop_set` |
| `outl page prop get <page> <key>`                | `outl_page_prop_get` |
| `outl page prop list <page> [--json]`            | `outl_page_prop_list`|
| `outl page prop delete <page> <key>`             | `outl_page_prop_delete`|
| `outl block prop set <id> <key>=<value>`         | `outl_block_prop_set` |
| `outl block prop get <id> <key>`                 | `outl_block_prop_get` |
| `outl block prop list <id> [--json]`             | `outl_block_prop_list`|
| `outl block prop delete <id> <key>`              | `outl_block_prop_delete` |

Page properties stay in the `key:: value` lines at the top of the page; the CLI never invents a new place to put metadata (see [docs/markdown-format.md](markdown-format.md)).
`delete` removes the key: it appends `Op::SetProp` with no value, which is what the tree already treats as removal.
`set` with an empty or whitespace-only value does the same removal, so `prop get` returns `PROP_NOT_FOUND` and the `.md` has no `key::` line.
The projection also skips an empty value an older log still holds, so a bare `key::` is not written back.
A block property is the same `key:: value` line indented under that block.
`<id>` is the block id `block append` and `block get` return.
`outl block prop delete`, and `set` with an empty value (`key=`), remove the key, so the rendered page does not keep a bare `key::` line.
`set` rejects a value that contains a newline, a carriage return, or a null byte (`INVALID_ARG`) and leaves the page untouched.
A `::` inside the value is kept (`url:: https://a::b` reads back as `https://a::b`).
`list` returns every property on the block, alphabetical by key.
The five hidden keys that carry the synced backlinks view (`outl-backlinks-filter`, `outl-backlinks-order`, `outl-section-fold-backlinks`, `outl-section-fold-nested-pages`, `outl-section-fold-namespace-mentions`) are not properties you edit here.
They are listed, with what each holds, in [Properties → The backlinks view](properties.md#the-backlinks-view).
`get`, `set` and `delete`, under both `page prop` and `block prop`, refuse them with `INVALID_ARG` and a sentence naming the real control, for example:

```text
`outl-backlinks-order` is the backlinks sort. Flip it with the arrow in the Backlinks header in the desktop or phone app, or `Ctrl+O` in the terminal.
```

The refusal and the `list` filter apply on a page root only (and on the workspace root node).
On an ordinary block the same name is a plain property: `block prop` reads, sets and deletes it like any other.
`page prop list` skips them on a page root.
MCP's `outl_page_prop_set`, `outl_page_prop_delete` and the `page_prop_set` op in `outl batch` go through the same check.
Keep a **page** property value to one line.
`page prop set` does not yet reject a newline the way `block prop set` does.
A multi-line value lands as a stray line inside the page's `key::` header, and the next write to that page is then refused with `PAGE_MARKDOWN_AHEAD_OF_LOG` until `outl reconcile --ahead-of-log` runs.

### Export

| CLI                                                  | MCP tool          |
|------------------------------------------------------|-------------------|
| `outl export hugo <page> --out=./content/posts/`     | `outl_export_hugo`|
| `outl export md <page>`                              | `outl_export_md`  |
| `outl export json <page>`                            | `outl_export_json`|

`export hugo` is the pipeline that drives avelino.run: frontmatter from page properties, block refs flattened, code blocks preserved.
`export md` is the same string `page render` returns.
`export json` is the full AST plus sidecar — the format an external tool would ingest.

`export hugo` writes `<out>/<slug>.md` and creates `--out` if it is missing.
The front matter is TOML (`+++`) with `title`, `slug`, `icon` when set, and every other page property as a quoted string, so a `draft:: false` property on the page becomes `draft = "false"` in the post.
`tags::` is the one exception: it is read the way `tag pages` reads it (`#a`, `[[Multi Word]]` as one tag, commas or whitespace between bare words), loses any leading `#`, and is written as a TOML array (`tags = ["a", "b"]`).
The `page-slug` and `page-kind` properties are left out.
The bare `outl export --to hugo` spelling is a legacy placeholder that only prints a pointer to the three subcommands above.

### Template

| CLI                                                                        | MCP tool                |
|----------------------------------------------------------------------------|-------------------------|
| `outl template list [--json]`                                              | `outl_template_list`    |
| `outl template apply <name> --page <slug> [--block <id>]`                  | `outl_template_apply`   |
| `outl template resolve <name> [--json]`                                    | `outl_template_resolve` |
| `outl template run <name> --page <slug> --block <id> [--params k=v …]`     | `outl_template_run`     |

`template list` finds every page with a non-empty `template::` property.
`template apply` deep-copies the template's subtree under a target block with variable substitution.
`template resolve` returns a callable template's code block language, source, and declared params.
`template run` executes a callable template — injects `--params`, runs its code block through the shared runtime, and writes the `> **result:**` subtree under `--block`.
The MCP tool takes `params` as an object (`{ "k": "v" }`).
`--block` (and `apply`'s optional `--block`) must belong to `--page`; a cross-page block returns `INVALID_ARG` (reprojection only touches `--page`, so a foreign anchor would silently drop the new blocks from disk).
See [Templates](templates.md) for the full guide.

### Batch

| CLI                                  | MCP tool      |
|--------------------------------------|---------------|
| `outl batch [--ops=<JSON\|->] [--json]` | `outl_batch`  |

`batch` runs a list of write ops sequentially in one workspace session.
Input shape:

```json
{
  "ops": [
    { "op": "page_create",       "args": { "slug": "ideas" } },
    { "op": "block_append_tree", "args": { "page": "ideas",
                                           "tree": { "text": "root",
                                                     "children": [{ "text": "child" }] } } },
    { "op": "page_prop_set",     "args": { "page": "ideas", "key": "icon", "value": "💡" } }
  ]
}
```

Supported `op` names: `page_create`, `page_update`, `page_delete`, `page_rename`, `page_merge`, `block_append`, `block_append_tree`, `block_insert`, `block_update`, `block_move`, `block_delete`, `block_toggle_todo`, `daily_append`, `page_prop_set`, `page_prop_delete`.
Each op's `args` mirror the matching standalone tool.
`page_rename` takes an optional `merge` boolean, and `page_merge` takes `source`, `target` and `confirm: true` (without it the op fails with `CONFIRM_REQUIRED`, like `page_delete`).

Each op's `args`, by name (a `?` is optional):

| `op` | `args` |
|---|---|
| `page_create` | `slug`, `title?`, `icon?`, `content?` (a forest, as for `page create --content`) |
| `page_update` | `slug`, `title?`, `icon?` |
| `page_delete` | `slug`, `confirm: true` |
| `page_rename` | `old_slug`, `new_slug`, `merge?` |
| `page_merge` | `source`, `target`, `confirm: true` |
| `block_append` | `page` or `parent`, `text` |
| `block_append_tree` | `page` or `parent`, `tree` |
| `block_insert` | `after`, `text` |
| `block_update` | `id`, `text` |
| `block_move` | `id`, `parent?`, `after?` |
| `block_delete` | `id`, `confirm: true` |
| `block_toggle_todo` | `id` |
| `daily_append` | `text`, `date?` |
| `page_prop_set` | `page`, `key`, `value` |
| `page_prop_delete` | `page`, `key` |

A missing required argument fails that op with `INVALID_ARG` (`missing required string \`id\``) and the batch stops there.
Success returns `{"applied": N, "results": [{"op": "...", "data": {...}}, ...]}`, one result per op in order.
Block ids made by an earlier op are in its `results[i].data`, so a script can chain on them in a second `batch`.
Ops in one request cannot refer to each other's output, so to create a page and fill it in one request, put the outline in `page_create`'s `content` or use `block_append_tree`.

**Semantics: stop-on-first-error.** When an op fails, earlier ops stay in the op log (they're already CRDT ops; we don't roll them back) and the response carries `failed_at`, `failed_op`, and `error` so the caller can decide what to do with the suffix that never ran.
CLI exit code is `1` in that case; MCP returns the payload via the normal envelope.

### Workspace / Admin

| CLI                                          | MCP tool                |
|----------------------------------------------|-------------------------|
| `outl` / `outl tui [<path>]`                 | —                       |
| `outl init <path> [--scope=global\|per-page] [--bare]` | —              |
| `outl serve [<path>] [--once] [--no-watch] [--no-sync] [--no-mcp]` | —           |
| `outl doctor [--json] [--repair] [--force]`  | `outl_workspace_doctor` |
| `outl reconcile [--ahead-of-log] [--allow-bulk-delete]` | —             |
| `outl recover [--apply] [--min-lines=N]`     | —                       |
| `outl compact [--apply] [--no-horizon] [--force]` | —                  |
| `outl mcp serve [--workspace=…] [--standalone] [--read-only] [--tools=a,b]` | — |
| `outl peer pair\|qr\|list\|remove\|status\|revoke-all` | —                 |
| `outl plugin init\|search\|list\|install\|run\|view\|config\|secret\|enable\|disable\|remove` | — |
| `outl sync`                                  | —                       |
| `outl telemetry status\|on\|off`             | —                       |
| `outl backup init\|now\|list\|restore\|status` | —                     |
| `outl theme [list\|show <name>]`             | —                       |
| `outl migrate-to-per-page-ops [<path>]`      | —                       |
| `outl workspace info [--json]`               | `outl_workspace_info`   |
| `outl import roam\|logseq\|logseq-db\|obsidian\|markdown\|evernote\|auto <src> <dst> [--dry-run] [--json] [--preserve-timestamps] [--no-assets] [--download-remote-assets] [--keep-source-ids] [--force]` | — |

`init`, `serve`, `reconcile`, `recover`, `compact`, `import`, `mcp serve`, `peer`, `plugin`, and `sync` are CLI-only on purpose — they're either interactive, long-running, or bootstrap commands that don't fit a tool-call shape.
`telemetry` is CLI-only for a different reason: it is a person's consent, and MCP is a program's surface rather than a person's.


Importing a graph has its own page: [**Importing a graph**](import.md) — sources and dialect translations, what `--force` does and why re-importing is opt-in, the resumable-without-`--force` rule, and the reconciliation table that accounts for every block the source held.

`outl plugin` manages the workspace's JS plugins (under `<workspace>/.outl/plugins/`), wrapping `outl-plugins`.
`init <NAME> [--id <ID>] [--dir <PATH>]` scaffolds a buildable starter project (manifest + `package.json` + `tsconfig` + `src/index.ts` + README); run `bun install && bun run build` inside it for an installable bundle.
`search [QUERY]` searches the official plugin registry (plugins.outl.app) by name, id, description or keyword; an empty query lists everything.
`list` loads every installed plugin and prints each one's version, enabled state, and the slash commands it contributes.
`install <SOURCE>` takes a local directory holding a `plugin.json` plus its bundle (the installed shape), **or** a `github:owner/repo[/subdir][#tag]` source.
A `github:` source is cloned at an immutable semver tag — the newest published tag when none is pinned, never a mutable branch.
It prints the permissions the manifest requests and asks for approval before copying the plugin in and freezing those permissions in the lockfile.
Pass `--yes` to approve non-interactively (required when stdin is not a TTY).
`run <PLUGIN_ID> <COMMAND_ID>` runs a contributed command and re-renders every page's `.md` afterwards, because the op log is the source of truth and the files are a projection.
`view <PLUGIN_ID> <SLUG>` prints the plugin's **text** view of a page to stdout, rendered through the page's `type::`.
A rich-only view, or a page the plugin renders no view for, prints one line to stderr and exits non-zero, so a script never reads an empty stdout as a blank view.
`config show <ID>` / `config set <ID> <KEY> <VALUE>` read and write the plugin's plaintext config in the lockfile (value coerced to the field's schema type).
`secret set <ID> <KEY> [--value <V>]` / `secret remove <ID> <KEY>` (alias `rm`) manage the plugin's secrets in the **OS keychain** — never in the workspace on disk.
`secret set` prompts for the value on a hidden line when `--value` is omitted (prefer that: a `--value` on the command line lands in your shell history).
`enable <ID>` / `disable <ID>` flip the plugin's `enabled` flag in the lockfile without uninstalling it.
`remove <ID>` (aliases `uninstall`, `rm`) deletes the plugin's directory and its lockfile entry.

`outl peer pair` takes an optional `--name <NAME>` — the label this device advertises to the other (shown in the peer's `outl peer list`).
It defaults to the machine hostname; the GUI clients default it to "desktop" / "mobile" and let the user edit it before pairing.

`--ticket -` reads the ticket from **stdin** instead of argv, for the 400-to-750-character string nobody wants to paste into a shell — `pbpaste | outl peer pair --ticket -`, or the same piped into `docker compose run -i`.

**The QR, and why it sometimes isn't printed.**
A ticket QR runs 77 to 101 columns, because a ticket carries one entry per direct address the endpoint found and a laptop with Tailscale and Docker bridges has plenty.
Past about two direct addresses it no longer fits an 80-column terminal, and one wider than the terminal wraps.
A wrapped QR is not a degraded QR — no camera decodes it, and nothing on screen says why — so `outl peer pair` measures the terminal first and prints a single line naming the width it needed instead.
`outl peer qr [<ticket>|-]` is how you get it back: it renders any ticket you already have and prints nothing else, so you can copy the ticket out of a narrow SSH window and render it in a wide one.
Unlike `pair`, it always prints (the width warning goes to stderr), because a command asked for a QR and nothing else has no useful way to refuse.
Error correction is `L` rather than the crate's `M` default, which is ~8 columns narrower — `M`'s redundancy is aimed at print, and this code is on a screen being photographed from close range.
Flattening the ticket's double base64 encoding looks like the bigger win and is not: it saves ~12 columns, still leaves the worst case over 80, and needs a ticket-format bump that would stop a phone on one release pairing with a laptop on another. The reasoning is on `outl_sync_iroh::ticket_qr`.
The mobile app pairs by camera, so for a phone the QR is the only practical route in.

`outl peer remove <id>` unpairs a device **on this machine only** — your other devices keep their own peer lists. For a lost or stolen device use `outl peer revoke-all`, which rotates the workspace identity so nothing that is not re-paired can sync again. It prompts for confirmation (`--yes` skips it). Scope, caveats and why rotation rather than a broadcast: [`docs/sync.md` → Managing peers](sync.md#managing-peers).

`outl sync` forces a one-shot P2P sync pass (bring the iroh transport up, exchange ops with every paired device, exit).
It's for scripts that mutate via the CLI and must flush to peers before the process dies — a normal short-lived CLI mutation can't keep a connection alive long enough.
The long-lived surfaces (`outl serve`, `outl mcp serve`, the desktop/TUI apps) sync continuously and don't need it.
If one of them is running on this machine, `outl sync` says so and exits without doing anything: a device binds one sync endpoint at a time, and that process is already pushing your ops out.

#### `outl serve` — the background daemon

Two halves, both on by default:

- the **file watcher** reconciles external `.md` edits into the op log (`--no-watch` turns it off);
- the **sync supervisor** holds this device's iroh endpoint so paired peers converge continuously (`--no-sync` turns it off).

`--once` reconciles every `.md` and exits; it implies neither half and conflicts with both flags.
Turning both halves off is a usage error rather than a process that runs and does nothing.

**It also serves MCP, by default.**
A Unix-domain-socket MCP server runs inside the daemon (`<device dir>/run/mcp-<hash>.sock`, directory 0700, socket 0600; no TCP), and `outl mcp serve` bridges to it when it is up (`outl mcp serve --standalone` opts out of the bridge).
`--no-mcp` turns the embedded server off; `--once` never starts it.
Every session shares the daemon's one workspace and the device actor, so agents no longer cost an ephemeral actor each or replay the op log themselves.
A socket that cannot be set up is a warning, never a startup failure.
See [MCP → Running beside `outl serve`](mcp.md#running-beside-outl-serve).

**A third job, and it runs in the other direction.**
The watcher carries `.md → tree`; nothing carried `tree → .md` in bulk, so when ops arrived by sync a page's `.md` stayed wrong until somebody opened it — **704 stale pages** on a real 2,574-page workspace.

So `serve` sweeps: after its initial scan (which makes `--once` the batch projection pass for free) and after each peer-ops reload, with a 30s floor.
It writes **only** pages whose re-projection removes nothing from disk; a page that would remove content lines is withheld for `outl doctor --repair`, which backs every file up and applies volume ceilings.
That gate also makes a **torn op log** safe without the sweep knowing anything about op-log health — a truncated replay renders *less* than disk holds, so every page it touches is withheld.
Measured: 710 pages re-projected in 30s, `outl doctor` from 745 warnings to 9, zero content lines lost across 2,848 files.
It reports the **change**, not the state — named on first sight, again when the set differs, once when it empties.
Full reasoning: [RFC 0260](rfcs/0260-tree-to-md-executor.md).

`--no-watch` does **not** sweep: its contract is holding the endpoint and nothing else, and it exists to sit beside a GUI that already projects the page it opens.

**The sync half defers.**
One endpoint per device identity, elected not assigned — so the supervisor asks for the lease every 30s and treats a refusal as a normal state.
A desktop or TUI that already holds the endpoint keeps it, and the daemon takes over when that process exits.
It does **not** hand the endpoint back: once the daemon holds it, a GUI started later loses and stays degraded (sync indicator never green, Refresh cannot force a pass) until the daemon stops.
Deferring on the way in is not the same as yielding once held, and only the first is implemented.
It also stands down entirely when no devices are paired, since holding the endpoint to sync with nobody only denies it to a GUI that could be using it to pair.
It re-reads `.outl/peers.json` and rebuilds the transport when a device is paired or removed, so a device paired *after* the daemon started is actually synced with.
A rebuild closes every open connection, so nothing else triggers one: a peer's address being refreshed in that file does not.

**Which flag to run permanently.**
The watcher emits ops, so it takes the exclusive per-actor write lock, and any process that loses the race for the device actor gets a fresh ephemeral actor and its own `ops-<ulid>.jsonl`.
A command that only reads (`outl workspace info`, `outl search`, `outl query`, and the other read subcommands) does not take that lock and does not mint.
A command that appends still does.
That is cheap for an occasional overlap and expensive for a daemon: `outl serve` running forever holds the device actor, so every later GUI or TUI launch mints one more op-log file.

The sync half has no such cost — the transport writes peer ops to `ops-<peer>.jsonl` and uses your actor id only for the vector clock it offers.
So:

- **`outl serve --no-watch`** — the mode to leave running beside a GUI you also use. No write lock, no ephemeral actors.
- **`outl serve`** — both halves, for a headless box where nothing else opens the workspace.

With `--no-watch` the embedded MCP holds no write lock while idle: it reads through a read open and takes the device actor only once a session calls a mutating tool, releasing it when the last session closes.
If a GUI holds that actor, the mutating tool fails with an explicit error (reads keep working) instead of minting an ephemeral actor.

That headless box is packaged: the repo ships a `Dockerfile` and a `docker-compose.yml` that run exactly this.
See [Self-hosting an always-on peer](self-hosting.md) — the pairing direction and the two persistent volumes are the parts that are not guessable.

`--no-watch` **exits non-zero when `[sync] transport` is `"file"`**, because holding the P2P endpoint is then the only job it had and there is none.
Exiting 0 there would read as success to a process manager, which would restart it into the same config forever.
Plain `outl serve` only warns: the watcher still has work.

**What it converges is the op log, not the `.md` files.**
The daemon never re-projects: peer ops land in `ops/`, the materialised tree is reloaded in memory, and the `.md` on that machine keeps whatever text it had.
They catch up the next time a client opens the workspace, or when `outl doctor --repair` runs.
Not on `outl reconcile`: with no flags that command **lists** the pages holding an unreconciled external edit and writes nothing, and its two writing modes (`--ahead-of-log`, `--allow-bulk-delete`) both go `.md` → op log, which is the opposite direction.
`doctor --repair` is the one that projects, writing every page whose `.md` is absent or drifted under the same invariant-8 guard.
So a headless box stays a correct *replica*; it is not a place to read current notes off disk.
Re-projecting from a daemon has to clear [invariant 8](../CLAUDE.md) first — overwriting a `.md` that holds content the log never saw is the one failure this project treats as unrecoverable — so it is deliberately not done here.

SIGTERM and SIGINT both shut down cleanly, releasing the endpoint lease.
That release matters: a lease left held by a killed process locks every outl process on the device out of an endpoint.


### `outl workspace info`

A summary of the workspace and its materialized tree.

```text
root:      /path/to/workspace
actor:     01J...
pages:     12
journals:  3
blocks:    89 (107 total nodes)
props:     214
tags:      7
backlinks: 31
assets:    4
trashed:   2
snapshots: 1 (12.4 KB)
modified:  2026-11-09T01:23:45Z
ops:       23,456 total
```

**`ops` is the persisted op-log total.**
It includes ops folded into the snapshot boot cache as well as the post-cutoff delta held in memory, so it matches the figure `outl doctor` reports without parsing every `.jsonl`.
The JSON also carries `ops_since_snapshot`, the in-memory delta above the snapshot cutoff; the human line only prints it when it differs from the total.

Other fields:

| Field | Meaning |
|---|---|
| `pages` / `journals` | Count by page kind. |
| `blocks` | Nodes that are not pages or journals. |
| `tree_nodes` | Total nodes in the materialized tree. |
| `properties` | Property bindings on all nodes. |
| `tags` | Unique tag names in properties: every name a `tags::` value declares (read like `outl tag list` reads it) plus structured tag values. `#tag` in block text is not counted here; `outl tag list` has those. |
| `backlinks` | Referencing blocks across the whole workspace. |
| `assets` | Files in `assets/`. |
| `trashed` | Nodes currently under the trash root. |
| `snapshots` / `snapshot_bytes` | Snapshot cache file count and size. |
| `last_modified` | Wall-clock time of the most recent persisted op. |

### Which command fixes what

Six commands touch workspace health, and they point in different directions.
Pick by symptom:

| What you see | Run | What it does | Writes? |
|---|---|---|---|
| Something feels off after a sync, a crash or a migration | `outl doctor` | Reports. Names each problem and what `--repair` would do. | No |
| `doctor` lists stale pages, a missing sidecar, a corrupt snapshot | `outl doctor --repair` | Re-projects `.md` from the op log, rebuilds sidecars, drops bad caches. Backs up every file first. | Projections and caches only, never `ops/` |
| `doctor` says a `.md` holds content no op recorded, or you edited files outside outl | `outl reconcile --ahead-of-log` | Turns that on-disk text into ops, so it exists in the log and syncs. | Yes, new ops |
| Block text came back shorter than you wrote it | `outl recover`, then `--apply` | Finds the earlier full revision in the op log and writes it back as a new edit. | Only with `--apply` |
| A page write was refused with `PAGE_MARKDOWN_AHEAD_OF_LOG` | `outl reconcile --ahead-of-log` | Same as above. The refusal names the command. | Yes, new ops |
| `ops/` is huge and every boot or first sync is slow | `outl compact`, then `--apply` | Drops provably inert ops. | Only with `--apply` |
| You deleted something and want it back | `outl trash list`, `outl trash restore <id>` | Moves the block back under its old parent. | Yes, one op |
| You want an older state of the whole folder | `outl backup list`, `outl backup restore <id> --into <dir>` | Extracts a snapshot **next to** your workspace. | Never into the workspace |

Run `doctor` first.
Run `reconcile --ahead-of-log` before `recover` when both apply.
Take `outl backup now` before any command that writes.

### `outl doctor`

The integrity check you run before trusting a migration, and after any sync weirdness.
**Read-only by default** — it reports, it never fixes, unless you pass `--repair`.
Exit code is `1` when the report carries any error, so it drops straight into a script or CI step.

Full check list, what `--repair` is allowed to touch, and the ceilings that make it stand down: **[doctor.md](doctor.md)**.

**Snapshots.**
`--repair` reclaims the boot cache the [snapshot GC](storage.md#snapshot-strategy) judges droppable, not only the undecodable ones — `outl_core::snapshot::gc` owns that verdict and `doctor` only phrases it.
A **superseded** snapshot (it decodes, but another outranks it) is reported as `info`, not a warning: nothing is wrong, there is just disk to reclaim.
An **unusable** one is a warning.
One that could not be *judged* — unreadable, or written by a newer build — is reported and **never** deleted: a file we could not read is not a file we read and proved bad.
Measured: 54MB in 4 files down to 13MB in 1.
`--repair` also collects abandoned snapshot scratch files — `snap-*.bin.tmp.<ulid>`, and the shared `snap-*.bin.tmp` older builds left behind (kind `prune_snapshot_tmp`, not backed up — a half-published write never became a record).
Reasoning: [RFC 0258](rfcs/0258-snapshot-cache-lifecycle.md).

### `outl reconcile`

The `.md` → op log direction, in three modes.

```
outl reconcile [<path>] [--ahead-of-log] [--allow-bulk-delete]
```

- **No flags** — a read-only listing of `.outl/orphans.log`, the blocks a past reconcile could not match to anything in the log.
  Writes nothing.
- **`--ahead-of-log`** — reconcile the pages whose `.md` holds content that exists in no op, bypassing the sidecar hash gate (it clears `last_synced_hash` so `reconcile_md` stops short-circuiting).
  Such a page is hash-faithful, so the ordinary reconcile reads it as in-sync and never looks at it.
  Opt-in, because it writes ops for content the log has never seen — a deliberate write, not a repair.
- **`--allow-bulk-delete`** — apply a deletion the orphan-volume guard refused (more than 500 blocks of a page, or more than 75% of one).
  It reaches **both** modes: the plain pass, which is where a refused page actually lives, and `--ahead-of-log`.
  Check what the `.md` holds before reaching for it — the guard fires on exactly the case where the file is the thing that is wrong.

**Pages it could not judge are counted and named.**
There are three states, not two: a page can be reconciled, read and found clean, or never read at all.
An `.md` that exists and will not open, a sidecar that will not parse, and a sidecar that records no block text *over a `.md` holding lines that need vouching for* are all the third.
A sidecar with no text whose page holds nothing but bare bullets is read as clean instead, because nothing on disk could be outside the log.
Reporting those made the list mostly empty pages, which teaches you to skim past the entries that mean something ([issue #332](https://github.com/outlmd/outl/issues/332)).
Each used to be dropped without a line of output, so a workspace where *every* page was skipped printed `no page holds content outside the op log` and exited `0` — a refusal that never reached the user, on the command you run precisely because a silent refusal already cost you content ([invariant 8](../CLAUDE.md)).
Both writing modes now end with the list:

```
2 page(s) could NOT be judged and were not reconciled:
  alpha — its `.md` could not be read
  gamma — its sidecar will not parse
None of these is clean — each was skipped before its content was read.
```

Two things are deliberately **not** on that list, because they are answerable rather than unreadable.
A page with no `.md` at all: there is no file, so nothing on disk can be outside the log, and that is the normal state of every page on a freshly paired device.
And an empty page whose sidecar records no text — `outl init` leaves two of those behind, and every page created for a `[[link]]` that was never filled is the same shape.
A skip list that fires on the happy path is one users learn to skim.

### `outl recover`

Recovers block text an `Op::Edit` truncated — the mirror of `outl reconcile --ahead-of-log`, reading a different source.
Both close the same gap ([RFC 0210](rfcs/0210-md-content-outside-op-log.md)), and neither replaces the other:

- `reconcile --ahead-of-log` reads the **`.md`**.
  It recovers content still on disk but in no op.
  It cannot help a page whose `.md` was already overwritten.
- `recover` reads the **op log**.
  The producer bug did not lose text into thin air: the reconcile that followed it emitted an `Op::Edit` carrying the *truncated* text, and the edit before that one — carrying the full text — is still in the append-only log.
  So a page whose `.md` was already overwritten before the guard existed is unreachable by the first and recoverable by the second.

**Read-only by default.**
A plain `outl recover` lists what it found and writes nothing.
`--apply` is the only writing mode, and what it writes is a **new** `Op::Edit` per block — the log is never rewritten (root `CLAUDE.md` invariant 1).

```
outl recover [<path>] [--apply] [--min-lines=N]
```

- `--min-lines` (default `1`) — only report a block that lost at least this many non-blank lines.
  A one-line loss is often ordinary editing, so the default is noisy on purpose: a false positive costs a line of output, a false negative costs the content.
  Raise it when the listing is too long to read.
- `--apply` — write the recovered text back.
  Additive by construction: a block only qualifies when its current text is a *prefix* of the revision being restored, so nothing the block shows today is dropped.
  `outl_actions::restore_truncated_block` re-checks that at write time rather than trusting the scan, and refuses a block that changed in between.

A `--apply` run re-projects the `.md` of every page it touched, best-effort.
The common, harmless outcome there is the page's `.md` already carrying the full text (only the *log* was truncated).
The re-projection guard reports and skips that page rather than overwrite it — nothing is lost, since the `.md` is the party that is ahead.
What it leaves behind is a **stale sidecar**: it still lists the truncated text, so the guard keeps refusing that page's future re-projections, and `outl serve --once` does not clear it (measured: 0 ops applied, the `.md` unchanged).
`outl doctor` names each such page and points at the fix, which is `outl reconcile --ahead-of-log` — that clears `last_synced_hash` and rebuilds the sidecar.

**Run `reconcile --ahead-of-log` first, then `recover`.**
Reconcile is the wider net (it recovers whole blocks the log never saw, not just truncated ones) and it refreshes sidecars, so running it first leaves `recover` with only the cases the `.md` genuinely cannot answer.
Measured on the workspace that surfaced issue #210: reconcile-first recovered 40 pages / 623 ops and left `recover` reporting 4 blocks holding 4 lines, all of them one-line editing artifacts.
Recover-first restored the same content as 4 blocks / 77 lines but parked two pages behind the guard until a reconcile ran anyway.

Cost is one op-log read per node in the workspace, since there is no cheaper prefilter that wouldn't itself be a second opinion about which blocks deserve a look.
Measured at ~4.7s over 67,213 nodes / 214k ops on the workspace that surfaced issue #210.

### `outl compact`

Drops provably-inert ops from the op log ([issue #110](https://github.com/outlmd/outl/issues/110)).
The log is append-only, replays on every boot and ships whole to every newly paired device, so its size is the ceiling on both — a real 2,574-page workspace carried **262MB of `ops/` for 28MB of markdown**.

It removes **one shape and only that shape**: a `Move` that restates the placement its own `Create` made immediately before it.
Every other op is copied through byte for byte.

```
outl compact [<path>] [--apply] [--no-horizon] [--force]
```

**Read-only by default.** A plain `outl compact` reports and writes nothing.

**The predicate is six conditions, not one, and [RFC 0256](rfcs/0256-op-log-compaction.md) is where the argument lives.**
The short reason: `Op::Create` is idempotent, so an adjacent `Create` + `Move` pair reads two ways that are indistinguishable in the file.
When the `Create` really created the node the `Move` is inert; when the node already existed the `Create` is the inert one and **the `Move` is doing the work** — which is what a trashed-then-restored block looks like, since deletion is `Move(node, TRASH_ROOT)`.
On that workspace the naive rule matched 99.9% of `Move` ops and the sound predicate matches **94.7%**; the 2,074 it declines are exactly the trashed-and-restored ones.

- `--apply` — rewrite the log.
  Refuses while any other outl process holds the workspace (exclusive `flock` on `.outl/.lock` plus a write lock on *every* actor), backs every file up to `.outl/compact-backup/<timestamp>-<ulid>/` and fsyncs **before** touching anything, then replaces via temp + `rename`.
  Deletes the index sidecars rather than rebuilding them — compaction invalidates every byte offset, and deleting has no failure mode where a rebuild writes a wrong one.
  Refuses outright on an unparseable record, on a directory it cannot read, and on the `PerPage` layout — and refuses **before any file is rewritten**, because "a damaged log is never rewritten" has to mean no file, not this file.
  Rewrites **only this device's `ops-<actor>.jsonl`**; every other actor file is reported and left alone.
  A peer's file is that device's own append-only log, and every file transport (iCloud, Syncthing, a shared filesystem) reconciles per path, last-write-wins.
  A shortened copy therefore wins the merge and takes with it every op that device had not yet shipped.
  Run the command on each device.
- `--no-horizon` — also compact history newer than the 30-day settling horizon.
  The horizon is not about the ops, which are inert the moment they are written; it is about **peers that have not delivered theirs yet**.
  It is measured against `min(newest op, now)`: anchoring it on the log alone would let one peer's wrong clock silently turn every run into `--no-horizon`.
  Drop it only on a workspace with no other device.
- `--force` — also rewrite other devices' op logs.
  Safe only when no file transport carries this workspace (a `transport = "iroh"` workspace inside a Dropbox folder is exactly the trap, which is why the config is not what decides).
  Also the only route to an `ops-<ephemeral>.jsonl` this device wrote in a past session: those are ours in fact, but an ephemeral actor leaves no binding behind, so they are not ours provably.

Measured: **62,209 of 217,811 ops dropped (28.6%)**, `ops/` 262MB → 195MB, materialized tree, properties and collapsed flags **byte-identical**, `outl doctor` reporting `integrity OK`.

### `outl telemetry`

Show or change whether this device sends crash reports.

Reporting is **on by default** ([RFC 0377](rfcs/0377-crash-reporting.md)), so this command is the whole opt-out for anyone working from the TUI or the terminal.
The desktop and mobile apps carry the same switch in their Settings, writing the same flag.

```
outl telemetry status   # is this device sending crash reports?
outl telemetry on       # start sending them
outl telemetry off      # stop sending them
```

**What a report carries:** the error message, where in outl's own source it happened (`file:line`), which client it was, its version, your OS and your CPU architecture.

**What it never carries:** page titles, block text, file paths, your workspace location, your hostname, your username, or an account — there isn't one.
Nothing in a report joins two of them into one person.
The full account of what is sent, where it goes and how long it is kept lives in [privacy.md](privacy.md).

The flag is `[telemetry] enabled` in `~/.config/outl/config.toml` — device-local, not per-workspace.
It is read at process start, before a workspace exists, which is exactly when a boot crash happens.
Consent is a property of the person rather than of the hardware, so a replicated `~/.config` carrying it to the next machine is the behaviour we want here, unlike the device actor.

Two things the command refuses to do quietly:

- **`status` never answers from a default.**
  A `config.toml` it cannot parse is named, and the command exits non-zero, because printing the on-by-default as though you had chosen it is the worst thing a switch like this can say.
- **`on` / `off` refuse to write over a config that did not parse.**
  They write the whole struct, so saving there would replace your theme, `vim_mode`, timezone and `[sync] transport` with defaults.
  Fix the file the error names, then run the verb again.

There is deliberately no generic `outl config set <key> <value>`: that needs a schema story for every key in `Config`, which is a much larger change than the one boolean this command owns.

### `outl backup`

Local, versioned snapshots of the workspace, kept as git commits **outside** the notes folder (under `~/.config/outl/backups/`).

```
outl backup init                     # set up (idempotent)
outl backup now [-m "message"]       # snapshot; says "nothing changed" when there is nothing to save
outl backup list [--limit=20]        # newest first: id, time, message
outl backup restore <id> --into <dir>
outl backup status                   # set up? when was the last one?
```

`restore` extracts into a directory you name and **never writes into the live workspace**.
You diff what came back and copy over what you want.
Needs `git` on your `PATH`.
Every snapshot checks that each `ops/*.jsonl` made it into the commit before it reports success.
Automatic snapshots, retention and the restore walkthrough: [Backups and restore](backups.md).
It takes the global `-w`, not a positional path.

### `outl theme`

Lists and describes the color presets, without opening the TUI.

```
outl theme                  # same as `outl theme list`
outl theme list             # one preset per line
outl theme show nord        # the style each TUI surface uses under that preset
```

Names are case- and separator-insensitive.
Use a name from `theme list` with `outl --theme <name>` for one run, or set `[theme] preset` in `config.toml` to keep it.
A theme file of your own in `~/.config/outl/themes/` appears in the list; one that fails to load is named on stderr instead of vanishing: [Theming](theming.md).

### `outl tui`

`outl` with no subcommand and `outl tui [<path>]` are the same thing: they open the terminal UI on the workspace.
On a terminal, pointing it at a folder with no `.outl/` asks whether to create a workspace there.
Keys and overlays: [TUI](tui.md).
The TUI honors `--theme <preset>` for one run.

### `outl migrate-to-per-page-ops`

Moves a workspace's op log from the default layout (one `ops-<actor>.jsonl` per device) to one file per device and page (`ops/<actor>/<slug>.jsonl`).
It is opt-in: nothing switches a workspace over automatically, and `outl init --scope=per-page` starts a new one that way.
It splits **this device's** log only, keeps the original as `ops/ops-<actor>.jsonl.v0.bak`, and fails with `no legacy op log` when there is nothing left to split, so a second run is harmless.
Layouts and why they exist: [Storage](storage.md).
`outl compact --apply` does not support the per-page layout yet and refuses it.

### `outl page history` / `outl block history`

What the op log says happened, newest first.
Read-only — neither writes an op.

```
$ outl page history buser-cto --limit 3
history of `buser-cto`
  2026-08-07 11:44  edited
      - **Volta do Slack**
      + **Volta do Slack** :slack:
  2026-07-16 12:24  deleted
      - 32 dias, até o abril/23
  2026-07-16 12:24  created

showing the 3 most recent of 174 events — `--limit` for more
```

`--limit` (default 50) caps the **listing**, never the count: the last line always names the total, so a truncated history can't read as a complete one.

Two rules worth knowing before you read the output, both owned by `outl_actions::timeline`:

- **A page's history includes the blocks deleted out of it**, with the text each one held when it went. That is usually why someone opens a history at all. A block moved to a *different* page goes with it and shows up there; `outl block history` follows one block wherever it has lived.
- **Not everything in the log is a change.** Folding a block, snoozing a reminder, a `page-slug` write, an `Op::Edit` that re-emitted a block's existing text, and a re-emitted `Create` / `Move` that moved nothing are all skipped. A reconcile produces those in volume — on the reference workspace one block's history was six rows of them around a single real edit.

For scripting, `--json` gives one flat object per event: `change` is `created` / `edited` / `deleted` / `restored` / `moved` / `property`, with `from` / `to` / `text` / `key` beside it, plus `physical_ms` and `logical` if you need the real HLC ordering rather than the rendered local time.

The desktop has the same read behind the `⏱` button in the page header.

## MCP

Every machine-shaped command above is also exposed as an MCP tool through `outl mcp serve` — same binary, same handler, same JSON shape.
Claude Desktop, Cursor, and any other MCP host plug straight into it.

→ [docs/mcp.md](mcp.md) covers the wiring, resources, prompts, and troubleshooting.
This document stays focused on the surface; how to attach it to a host lives over there.

## What does not map 1:1 (and that's fine)

- **Bootstrap and repair commands** (`init`, `reconcile`, `recover`, `compact`, `backup`, `mcp serve`) stay CLI-only.
  They are one-time, interactive or long-lived, and a tool call is the wrong shape for them.
- **Long-running watchers** (`serve`) stay CLI-only.
  MCP tools are request/response; the file watcher is a process, not a tool.
- **Destructive commands** (`page delete`, `page merge`, `block delete`) accept `--confirm` on the CLI and require `confirm: true` in the MCP input.
  Without it, the tool returns `{ "code": "CONFIRM_REQUIRED" }` and the operation is a no-op.
- **Importers** (`outl import …`) stay CLI-only — they're one-time migrations, not workspace ops.
- `page history` / `block history` — read-only, and their handlers print rather than returning a `Value`, so they need the ordinary `fn(ctx, …) -> Result<Value, ApiError>` extraction before they can be registered. Tracked with [#241](https://github.com/outlmd/outl/issues/241).

## Source layout

For contributors.
The CLI and the MCP shim are siblings inside `outl-cli`, and both delegate to `outl-actions`.
No business logic lives in either layer.

```text
crates/outl-cli/src/
├── main.rs        # dispatch only
├── cli.rs         # every clap declaration: a flag without a row on this page is a flag nobody finds
├── output.rs      # JSON envelope, error codes, exit codes
├── startup.rs     # workspace path resolution, tracing setup
├── ws.rs          # open a workspace for read / write / resident use
├── cmd/           # one file per subcommand (page.rs, block.rs, doctor/, serve/, backup.rs, ...)
└── mcp/
    ├── mod.rs, protocol.rs   # stdio transport
    ├── tools/                # registry.rs (schemas) + dispatch.rs (handlers)
    ├── resources.rs          # outl:// URIs
    ├── prompts.rs            # /outl-* prompts
    └── embedded.rs, socket.rs  # the MCP server `outl serve` hosts
```

## Command index

Everything `outl --help` lists, by what you are trying to do.

| Goal | Commands |
|---|---|
| Start | `init`, `import`, `tui` (or bare `outl`) |
| Write | `daily append`, `capture`, `page create\|update\|delete\|rename\|merge`, `block append\|append-tree\|insert\|update\|move\|delete\|toggle-todo`, `asset add`, `template apply\|run`, `batch` |
| Read | `daily today\|get\|range`, `page get\|list\|render`, `block get\|tree`, `search`, `query`, `tag list\|pages`, `backlinks page\|block\|embed`, `page prop get\|list`, `block prop get\|list`, `template list\|resolve`, `workspace info` |
| Properties | `page prop set\|get\|list\|delete`, `block prop set\|get\|list\|delete` |
| Undo and history | `trash list\|restore`, `page history`, `block history` |
| Publish | `export hugo\|md\|json` |
| Keep it safe | `backup`, `doctor`, `reconcile`, `recover`, `compact` |
| Sync | `peer pair\|qr\|list\|remove\|status\|revoke-all`, `sync`, `serve` |
| Agents | `mcp serve`, `serve` (embedded MCP) |
| Extend and tune | `plugin`, `theme`, `telemetry` |
| Storage layout | `migrate-to-per-page-ops` |

Still ahead: the `outl query --raw='…'` DSL (it rejects today with `INVALID_ARG`).
