# Query code blocks

` ```query ` is a fence language that runs a declarative DSL against the workspace and renders matching blocks as **live embed references** (`!((blk-XXXXXX))`), not copies.
Toggling a TODO on the original block is reflected everywhere the query result appears.

It solves the "tasks scattered across notes" problem ([issue #139](https://github.com/outlmd/outl/issues/139)) without introducing a separate task manager — every block is already a potential task via the `TODO` / `DONE` prefix.

> **Why a line-oriented DSL in a code fence and not datalog:** [RFC 0139](rfcs/0139-query-language.md).

## How it works

1. You write a ` ```query ` fence inside any page.
2. On page load, the query runtime scans the workspace's block index (`WorkspaceIndex`) — every block in every page and journal.
3. Blocks matching **all** directives (implicit AND) are collected, sorted, and optionally limited.
4. Each match is rendered as a child bullet containing `!((blk-XXXXXX))` — an embed reference to the original block.
5. The result is a **live view**: edit the original block and every query that surfaces it updates on the next run.

Query blocks **auto-run on every page load** — they never need `gx` or the `auto-run::` property.
Results depend on workspace state, not the fence body, so caching by source-hash would be incorrect.

## Syntax

Each line is a `key: value` directive.
Lines are implicitly ANDed — a block must match every directive to appear in the results.
Blank lines and `#`-prefixed comments are ignored.

````markdown
- ```query
  # all open tasks tagged #ops, sorted by page
  status: todo
  tag: ops
  sort: page
  limit: 50
  ```
````

### Directives

| Key | Example | Description |
|-----|---------|-------------|
| `status` | `status: todo` | Filter by task state: `todo` (not started), `doing` (started), `done` (completed), or `open` (**any** task, DONE included) |
| `tag` | `tag: ops` | Block carries `#ops` or a tag nested under it (`#ops/deploy` matches; `#opsec` does not) |
| `prop` | `prop: status` | Block carries the property `status::`. `prop: status: done` narrows it to one value |
| `kind` | `kind: journal` | Hosting page kind: `journal` or `page` |
| `since` | `since: 7d` | Journal within N days. Units: `d` (days), `w` (weeks), `m` (months) |
| `text` | `text: deploy` | Every word in the block text, any order (case-insensitive) |
| `sort` | `sort: page, status` | Sort criteria, applied left-to-right. Keys: `page`, `status`, `text` |
| `limit` | `limit: 50` | Maximum number of results |
| `templates` | `templates: include` | Also return blocks on template pages. Default `exclude`, see [Template pages](#template-pages-are-excluded) |

Details the table cannot hold:

- **A task is a block that starts with `TODO `, `DOING ` or `DONE `**, or the checkbox spellings `[ ]`, `[/]`, `[x]` and `[X]`.
  A `- [ ] buy milk` block answers `status: todo` the same as `- TODO buy milk`.
  The legacy quote-first spelling `> TODO buy milk` is a task here too, even though the desktop and mobile outline treat it as plain text until the first toggle rewrites it to `TODO > buy milk`.
- **`since: 7d` means a journal dated in the last 7 days.**
  `w` is 7 days and `m` is 30 days, not a calendar month.
  Ordinary pages never match `since:`, so `since:` already implies a journal; `kind: journal` beside it is optional but reads better.
- **`text:` searches the whole block text, task marker included.**
  `text: todo` matches every `TODO` block, because the word is in the text.
  Use `status:` to ask about state.
  `text: deploy prod` matches a block with both words anywhere in it, and `not-text: deploy prod` drops the blocks carrying all of them.
  A whitespace-only value is a parse error.
- **`tag:` reads tags the way the editor does.**
  A `#ops` inside a `` `code span` `` is not a tag, and `**#ops**` is.
- **`sort:` orders `status` as TODO, DOING, DONE** (a block that is not a task sorts with TODO), and `page` and `text` alphabetically.
  Without `sort:` the order is unspecified, so add `sort: page` for a stable list.
- **Results are blocks, not pages.**
  A block under a tagged parent does not inherit the tag; put the tag on the block you want back.

Every **filter** above also exists as `not-<key>`, taking the same values: `not-status`, `not-tag`, `not-prop`, `not-kind`, `not-since`, `not-text`.
`sort`, `limit` and `templates` are not filters and have no negative — `not-sort` and `not-templates` are rejected as unknown keys.

Every directive is repeatable and every line ANDs, positives included: two `tag:` lines mean "carries both", two `not-tag:` lines mean "carries neither".

### Template pages are excluded

A page with a non-empty `template::` property is a template, and its blocks are placeholders.
A query never returns them, so the `TODO` questions of a `templates/entrevista` page do not fill every task list.
`templates/journal`, which `outl init` creates, is a template too.
A blank `template::` value does not make a page a template.

Blocks created from a template carry `from-template:: <name>` and live on an ordinary page, so they keep appearing.

To see the template pages again, add one line:

````
```query
status: todo
templates: include
```
````

On a workspace with one template page holding three `TODO` blocks and one ordinary `TODO`, `status: todo` returns 1 block and `status: todo` plus `templates: include` returns 4.
`templates: exclude` is the default and is accepted for clarity.
Any other value is a parse error.
`sort` and `limit` apply after the exclusion, so `limit: 5` counts only visible blocks.

### Negative filters

`not-<key>` is the exact complement of `<key>`, and not by convention: the parser reads `not-tag: x` by parsing `tag: x` and wrapping the result, and the engine answers it with one `!`.
There is no second matcher to disagree with the first, so a fence carrying both `tag: x` and `not-tag: x` returns nothing — for every key, including ones added later.

Repeated lines **exclude more**, they do not widen.

````markdown
- ```query
  status: todo
  tag: work
  not-tag: research
  not-tag: future
  not-tag: someday
  sort: page, status
  limit: 100
  ```
````

`not-since:` is the one that reads oddly, and it reads oddly because it is honest: `since: 7d` means "a journal dated within 7 days", so `not-since: 7d` means everything else — including every ordinary page, which was never a journal.
Read it as `!since`, not as "older than". `not-since: 7d` plus `kind: journal` is the one you probably wanted.

Matching stops at the tag boundary on both sides.
`not-tag: work` drops `#work` and `#work/ops`, and leaves `#workflow` alone — a substring negative would hide live work behind a filter written to hide something else, with nothing on screen to notice.

`prop: key` asks only whether the property is present; `prop: key: value` narrows to one value.
A dangling colon (`not-prop: status:`) is a **parse error**, not a wildcard: reading it as "any status" would drop far more than the query asked for.
The `.md` spelling is accepted too, so `prop: status:: done` works.

The same rule covers tags. `not-tag:` with no name is rejected, and so is a name outside the tokenizer's alphabet (letters, digits, `-`, `_`, `/`) — the DSL has no trailing comments, so `not-tag: research # parked stuff` would otherwise build a filter that can never equal a tag and quietly exclude nothing.
A leading `#` is fine: `not-tag: #research` and `not-tag: research` are the same filter.

`tag:`, `prop:` and `text:` match their values **case-insensitively**: `prop: Status: Done` and `prop: status: done` are the same filter.
Directive keys and the fixed vocabularies (`status: todo|doing|done|open`, `kind: page|journal`, `sort: page|status|text`) are literal and lowercase; `STATUS: TODO` is a parse error, not a match.

## Examples

### All open tasks across the workspace

````markdown
- ```query
  status: todo
  sort: page
  ```
````

### What I'm in the middle of

````markdown
- ```query
  status: doing
  sort: page
  ```
````

`status: todo` does **not** include these — once a task is started it answers to `doing`, and `open` is the filter that covers every task regardless of state.

### Today's open tasks in journals

````markdown
- ```query
  status: todo
  kind: journal
  since: 1d
  ```
````

### Tasks tagged #sprint-planning, grouped by page

````markdown
- ```query
  status: open
  tag: sprint-planning
  sort: page, status
  limit: 100
  ```
````

### Blocks mentioning "deploy" in the last week

````markdown
- ```query
  text: deploy
  kind: journal
  since: 7d
  ```
````

### All completed tasks

````markdown
- ```query
  status: done
  sort: page
  ```
````

### Open work tasks, minus the parking lot

````markdown
- ```query
  status: todo
  tag: work
  not-tag: someday
  not-prop: status: parked
  sort: page
  ```
````

## How results render

The query runtime returns `OutputFormat::Embeds`, which tells the orchestrator to render each result as a child bullet with an embed reference instead of dumping stdout text.

The rendered structure under the ` ```query ` block looks like:

````markdown
- ```query
  status: todo
  ```
  - > **result:** (3 blocks)
    - !((blk-abcdef))
    - !((blk-ghijkl))
    - !((blk-mnopqr))
````

When the page is opened in the TUI or desktop, each `!((blk-…))` expands to show the original block's text and subtree.
Because these are embeds — not copies — toggling a TODO on the original block updates the query result on the next page load.

### Cycling a result's state in place (TUI)

In the TUI a result row is a block whose whole text is one `!((blk-…))` embed token.
`Ctrl+T` on such a row cycles the **source** block's task state (`none → TODO → DOING → DONE → none`) rather than prefixing the token itself — prefixing it would turn the reference into `TODO !((blk-…))` and destroy it.
The source page is saved through the normal reconcile path (stable IDs), then the page's auto-run blocks re-run against the freshly-patched index, so the list reflects the change on the spot: a `status: todo` query drops a just-completed item without a reload.
`Enter` on a result row is unchanged — it opens the source page and lands the cursor on the referenced block.
On desktop and mobile, a click or tap on a result row does the same: it opens the source page with the block selected.

## When something looks wrong

A fence that does not parse puts the problem in the result child instead of leaving the page unchanged: ``> **result:** `error: line 2: unknown key: 'tags'` ``.
The line number counts from the first line of the fence body.

| You see | Why | Fix |
|---|---|---|
| `unknown key: 'tags'` | The key is `tag`, singular. Keys are literal and lowercase | `tag: ops` |
| `status must be 'todo', 'doing', 'done', or 'open'` | `status: TODO` is uppercase, or a typo | Lowercase, one of the four |
| `expected 'key: value'` | A line with no colon | Add `key: value`, or start the line with `#` to comment it out |
| `tag 'research # parked' contains ' '` | The DSL has no trailing comments, so the tail became part of the name | Put the comment on its own line, starting with `#` |
| `prop 'status:' has no value` | A colon with nothing after it | Drop the colon to match any value |
| `unknown key: 'not-sort'` | `sort` and `limit` have no negative | Remove the line |
| `templates: must be 'include' or 'exclude'` | Any other value after `templates:` | Use one of the two |
| `(0 blocks)` | Nothing matches every line. Lines AND together, so one wrong filter empties the list | Remove lines until results appear, then add them back one at a time |

A query fence re-runs when its page loads, on the TUI, desktop and mobile alike, so no client needs a key press.
A block you changed on another page shows up in the list the next time this page loads.
On the phone, pull to refresh and coming back to the app run it too.
A query you just wrote runs without leaving the page from the **Run** button on the desktop, or from **Run query** in the block's long-press menu on mobile.

## Architecture

| Component | Location | Role |
|-----------|----------|------|
| DSL parser | `crates/outl-exec/src/runtimes/query/dsl.rs` | Line-by-line `key: value` parse into `Query` struct |
| Execution engine | `crates/outl-exec/src/runtimes/query/engine.rs` | Filter + sort + limit against `WorkspaceIndex` |
| Runtime + public API | `crates/outl-exec/src/runtimes/query/mod.rs` | `QueryRuntime` (returns `OutputFormat::Embeds`, `auto_run() == true`) plus `QueryParams` / `run_query_*` |
| Tag boundary predicate | `crates/outl-md/src/tag.rs` (`text_contains_tag_or_child`) | Single owner of "does this text carry `#tag` or a child of it" |
| Orchestrator | `crates/outl-exec/src/orchestrate.rs` | Detects `Embeds` format, calls `upsert_result_embeds` |
| Result rendering | `crates/outl-exec/src/result_block.rs` (`upsert_result_embeds`) | Creates child bullets from stdout lines |
| Feature flag | `crates/outl-exec/Cargo.toml` (`lang-query`) | On by default in the workspace |
| Language aliases | `crates/outl-md/src/lang.rs` (`KNOWN_ALIASES`) | `query` and `tasks` both resolve to `query` |

The runtime uses the index its caller injected (`ExecContext::index`) and falls back to building one from `ctx.workspace_root` when there is none — no incremental index today.
On the fallback path every fence execution re-reads and re-parses the whole workspace, so a caller that already holds a `Workspace` should derive the index once (`outl_actions::index::derive`) and pass it in.
Every shipping caller now does: the TUI's auto-run loop passes the index it already maintains, and the desktop / mobile sweep reads one index off disk before it takes the workspace lock (the desktop's is the shared warm one).
The fallback remains for an embedder that has neither.
For workspaces under ~1000 pages this is sub-second; the per-page op log shards plan ([`docs/sync.md`](sync.md)) will be needed before 10k pages.

## Relationship to `{{query: ...}}`

The inline token `{{query: ...}}` is a **legacy Roam-ism** — the parser treats it as opaque text.
The ` ```query ` code block supersedes it: it's standard CommonMark (no magic tokens), reuses the existing exec infrastructure, and produces live embeds instead of static text.

There are no plans to implement the inline `{{query: ...}}` DSL.
If a future need arises, it would be a separate parser token, not a reuse of the code block runtime.

## Extensibility

The DSL is designed to grow without breaking existing queries.

Planned filters (not yet implemented):

| Key | Description |
|-----|-------------|
| `page` | Filter by hosting page slug (`page: inbox`) |
| `group` | Group results by field (`group: page`) |

There is no general boolean grouping, and no OR across positive filters — "tagged `#meeting` **or** `#code-review`" cannot be said in one fence ([issue #323](https://github.com/outlmd/outl/issues/323), open question 3).
That is a grammar change, not another `Filter` variant, so it is deliberately not bolted onto the flat directive list.

New filters are `enum Filter` variants in `crates/outl-exec/src/runtimes/query/dsl.rs` — one match arm in `engine.rs` per filter, no parser change needed beyond recognizing the key.
**The negative comes for free and must stay that way.** `not-<key>` parses `<key>` and wraps it in `Filter::Not`, which the engine answers with one `!`, so a new directive ships negatable without extra work. A hand-written `NotFoo` variant is the thing to refuse in review: it is a second opinion about what `foo` means, and the direction it drifts is the one that silently removes results.

## Plugin SDK API (`outl.query`)

The query engine is also available as a **structured API** inside JS code blocks and plugins.
Instead of the DSL string, pass a plain object — both paths converge on the same engine.

```js
// Inside a ```js block or plugin:
const tasks = outl.query({
  status: "todo",
  tag: "ops",
  notTag: ["someday", "future"],
  notProp: "status: parked",
  notText: "wontfix",
  sort: "page",
  limit: 50,
});

for (const t of tasks) {
  const mark = t.status === "done" ? "[x]" : "[ ]";
  console.log(`${mark} ${t.text} — (${t.page})`);
}
```

### Parameters

| Field | Type | Description |
|-------|------|-------------|
| `status` | `"todo"` \| `"doing"` \| `"done"` \| `"open"` | Filter by task state (`"open"` is any task, DONE included) |
| `tag` | `string` | Block carries `#tag` or a tag nested under it |
| `prop` | `string \| string[]` | Require each property: `"key"`, or `"key: value"` |
| `kind` | `"journal"` \| `"page"` | Hosting page kind |
| `since` | `string` | Duration: `"7d"`, `"2w"`, `"3m"` |
| `text` | `string` | Every word, any order (case-insensitive) |
| `sort` | `string` | Sort key: `"page"`, `"status"`, `"text"` |
| `limit` | `number` | Max results |
| `includeTemplates` | `boolean` | Also return blocks on template pages (default `false`). Any non-boolean is an error |

And one negative per filter, taking the same values: `notStatus`, `notTag`, `notProp`, `notKind`, `notSince`, `notText`.
`prop`, `notTag` and `notProp` accept a string or an array of strings; the rest take one string.
A non-string array entry is an error, not a silent drop — dropping one quietly hands back the rows the caller asked to exclude.

All fields are optional — `outl.query({})` returns every block except those on template pages.

### Result shape

Each hit is an object:

```ts
interface QueryHit {
  handle: string;   // "blk-XXXXXX"
  text: string;     // block text, task prefix stripped
  status: string | null;  // "todo", "doing", "done", or null (not a task)
  page: string;     // hosting page slug
}
```

### Rust API

The same engine is available as `outl_exec::run_query_structured` for code that runs outside the JS runtime:

```rust
use outl_exec::{QueryParams, run_query_structured};

let params = QueryParams {
    status: Some("todo".into()),
    tag: Some("ops".into()),
    not_tag: vec!["someday".into()],
    not_prop: vec!["status: parked".into()],
    ..Default::default()
};
let hits = run_query_structured(&params, &workspace_root)?;
```

## Not the same thing as `outl query`

The CLI's `outl query` filters **pages**; this DSL filters **blocks**.
They share a name and not a matcher: `outl query --tag=ops` asks whether the page's subtree mentions `#ops` *exactly and case-sensitively*, while `tag: ops` here also answers for `#ops/deploy` and ignores case.
A property filter is spelled `--prop key=value` there and `prop: key: value` here, and the CLI's reads the page's **own** `key::` property rather than properties on blocks inside it.
Each negative is the exact complement of the positive **on its own surface**, which is the guarantee that actually matters — see [`cli.md`](cli.md) for the page-level flags.
