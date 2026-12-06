# Shared primitives — editing actions and client features

Everything a client calls to *change* a workspace or render a user-facing feature: block mutations, pages and journals, backlinks, code-block execution, undo / redo, templates, reminders, and the `@outl/shared` TS surface every GUI client wraps.
Every entry here routes its mutations through `Workspace::apply` — the op log stays the source of truth.

Part of the **Shared primitives catalog** — the index of every part lives in [`shared-primitives.md`](shared-primitives.md).

**Before writing any helper, scan these tables first.**
Most "I need a small string transform / id helper / md coercion / tree walk" needs already have an owner here —
the cost of finding the existing one is a `grep`;
the cost of missing it shows up later as drift between two parallel implementations (the user is the one who hits the divergence).

For the reuse-first rule (why this matters, past drift incidents, what to do when a primitive doesn't exist yet), see [Contributing → Reuse-first](contributing.md#reuse-first-no-parallel-implementations).

---

## 1. Block mutations (outl-actions::block + collapsed + todo + quote)

Every entry here routes through `Workspace::apply` — never build a `LogOp` from a client and apply it directly.

| Intent | Use this | File |
|---|---|---|
| Append a single block under a parent | `outl_actions::block::append_block` | `crates/outl-actions/src/block/create.rs` |
| Append a tree / forest (with children) under a parent | `outl_actions::block::append_tree` / `append_forest` (uses `BlockTreeSpec` → returns `BlockTreeOutcome`) | `crates/outl-actions/src/block/forest.rs` |
| Create sibling before a block (vim `O`; floor-slot swap when the anchor is first child) | `outl_actions::block::create_before` | `crates/outl-actions/src/block/siblings.rs` |
| Create sibling after / child under a block | `outl_actions::block::create_after` / `create_under` | `crates/outl-actions/src/block/siblings.rs` + `block/create.rs` |
| Create sibling after a block, appending at page end when the anchor is stale | `outl_actions::block::create_after_or_append` (the desktop/mobile `create_block` stale-anchor fallback — one owner, no per-client duplication) | `crates/outl-actions/src/block/siblings.rs` |
| Create sibling **before** a block, appending at page end when the anchor is stale | `outl_actions::block::create_before_or_append` (the `O` / new-block-above counterpart of `create_after_or_append` — same stale-anchor tolerance so a concurrent sync reload that re-mints the id never surfaces `block <id> is not in the tree`) | `crates/outl-actions/src/block/siblings.rs` |
| Where `o` / `O` on a **backlink row** lands, and whether a row will draw it: `o` on a citing row (depth 0) is the citing block's first child (unfolded in the same batch), every other case is the outline's sibling. Three clients ask, so a second copy is how `o` means one thing on the phone and another in the terminal | `outl_actions::create_from_backlink_row` / `RowLanding::for_row` / `RowLanding::is_drawn` / `RowSide` | `crates/outl-actions/src/backlinks_create.rs` |
| Create the first child of a block (ahead of the children already there) | `outl_actions::create_first_child` | `crates/outl-actions/src/block/siblings.rs` |
| Edit a block's text | `outl_actions::block::edit_text` | `crates/outl-actions/src/block/edit.rs` |
| Split a block at a character offset (Enter mid-text): head stays in the block, tail becomes a new sibling right after it, children stay with the head | `outl_actions::block::split_block` | `crates/outl-actions/src/block/split.rs` |
| Move a block to sit **after an arbitrary target** (cut-and-paste-block; crosses pages; one `Op::Move`, preserving id + refs; rejects self-subtree cycles) | `outl_actions::block::move_after` | `crates/outl-actions/src/block/moves.rs` |
| Indent / outdent / move up / move down a block | `outl_actions::block::indent` / `outdent` / `move_up` / `move_down` | `crates/outl-actions/src/block/moves.rs` |
| Re-parent a block under an arbitrary page/block (cross-page move) | `outl_actions::block::move_under` | `crates/outl-actions/src/block/moves.rs` |
| Delete a block (`Move(node, TRASH_ROOT)`, **never** physical) | `outl_actions::block::delete` | `crates/outl-actions/src/block/moves.rs` |
| Is this node still **live** — the tree holds a record for it, and that record is not under the trash. **The single owner of what "live" means**, and the `bool` half of the private `block::ensure_live`, which asks it. `contains` alone is not the question (invariant 6 keeps a deleted block's record, so it answers yes) and neither is `is_trashed` (an id the tree never held — a transient `NodeId` from a sidecar-less page — has no record to walk from). Both cross-page backlink write gates hand-rolled the pair until they asked this, which is two more places for `Result`-shaped and `bool`-shaped callers to disagree | `outl_actions::is_live` (`tree::is_live`) | `crates/outl-actions/src/tree/traverse.rs` |
| Reveal a block: open every folded ancestor between it and its page, in one batch, writing nothing when none is folded | `outl_actions::unfold_ancestors` (`ancestors_below_page` is the read-only walk under it) | `crates/outl-actions/src/collapsed.rs`, `tree/traverse.rs` |
| Toggle a block's collapsed flag (converges via `Op::SetCollapsed`) | `outl_actions::collapsed::toggle_block_collapsed` / `set_block_collapsed` | `crates/outl-actions/src/collapsed.rs` |
| Rank the workspace's property keys by use (what to suggest when the user adds a property) | `outl_actions::property::known_keys` | `crates/outl-actions/src/property.rs` |
| Read a page's own `key:: value` pairs, structural keys filtered out | `outl_actions::property::page_properties` | `crates/outl-actions/src/property.rs` |
| Decide whether a property key is the page model's book-keeping (`page-slug` / `page-kind` / `page-source` / `page-frontmatter`) rather than user metadata | `outl_actions::tree::is_page_model_key` | `crates/outl-actions/src/tree/props.rs` |
| Order a block's or page's properties the way every surface shows them (**alphabetical by key**, a decision rather than a fallback: `Op::SetProp` carries no position slot, so declaration order is not in the log). Eight callers kept their own `sort_by` and happened to agree; `crates/outl-actions/tests/property_order_owner.rs` is the ratchet against a ninth | `outl_actions::tree::sort_in_presentation_order` | `crates/outl-actions/src/tree/props.rs` |
| Cycle / split / read task state — TODO → DOING → DONE, encoded as a text prefix. `TodoState::prefix` is the one owner of the marker spelling, and the widths differ (`DOING ` is 6 chars), so measure it instead of assuming | `outl_actions::todo::cycle_todo` / `split_todo` / `TodoState` / `TODO_PREFIX` / `DOING_PREFIX` / `DONE_PREFIX` | `crates/outl-actions/src/todo.rs` |
| Set TODO/DONE state outright (not "advance one step") | `outl_actions::todo::set_todo` | `crates/outl-actions/src/todo.rs` |
| Toggle TODO/DONE on a block in one call | `outl_actions::block::toggle_todo` | `crates/outl-actions/src/block/edit.rs` |
| Read / toggle blockquote state (encoded as `"> "` text prefix, CommonMark-compatible) | `outl_actions::quote::is_quote` / `split_quote` / `toggle_quote` / `QUOTE_PREFIX` | `crates/outl-actions/src/quote.rs` |
| Toggle blockquote on a block in one call | `outl_actions::block::toggle_quote` | `crates/outl-actions/src/block/edit.rs` |

---

## 2. Pages and journals (outl-actions::page + journal)

| Intent | Use this | File |
|---|---|---|
| Page-property keys (constants — don't hardcode the strings) | `outl_actions::page::SLUG_KEY` / `KIND_KEY` / `TYPE_KEY` / `TITLE_KEY` | `crates/outl-actions/src/page.rs` |
| Canonical `type::` value marking a page as a person (`@` mention autocomplete filter) | `outl_actions::page::PERSON_TYPE` | `crates/outl-actions/src/page.rs` |
| Page metadata (slug, kind, title, **`page_type`**) for a node id | `outl_actions::page::page_meta` / `PageMeta` / `PageKind` | `crates/outl-actions/src/page.rs` |
| Validate a slug for filesystem safety (`..`, `/`, `\`, control chars) | `outl_actions::page::is_valid_slug` | `crates/outl-actions/src/page.rs` |
| Derive a **deterministic page/journal-root id** from slug (so every creation path — in-app, `outl-md` reconcile, desync recovery — converges on ONE root; the single owner) | `outl_core::NodeId::from_slug` (thin wrapper `outl_actions::page::page_id_from_slug`) | `crates/outl-core/src/id.rs` |
| Find / list / create-if-missing pages (`find_by_slug` resolves a deterministic winner when a slug has >1 root, so a split-brain workspace stops flickering pre-merge) | `outl_actions::page::find_by_slug` / `list_all` / `open_or_create` | `crates/outl-actions/src/page.rs` |
| Repair a split-brain workspace where a slug has >1 page/journal root (re-parents every child under the canonical root, trashes the emptied duplicates, all via `Op`s so it converges on every device; idempotent) | `outl_actions::merge_duplicate_slug_roots` (impl `outl_actions::page_merge`) | `crates/outl-actions/src/page_merge.rs` |
| Merge one page into another (moves the source's top-level blocks under the target with ids intact, unions `alias::` / `tags`, copies absent properties and reports scalar conflicts with the dropped value, makes the source's slug + title aliases of the target, rewrites every mention, then trashes the source; idempotent, and a re-run moves late blocks; refuses a journal source and a self-merge; caller runs `commit_page` over `touched_pages` and `remove_page_projection` on `source`). RFC 0557 | `outl_actions::merge_pages` / `MergeReport` / `PropertyConflict` | `crates/outl-actions/src/merge_pages.rs` |
| Rename a page (slug and/or title) and respell every mention in the same batch; a taken name is `ActionError::PageExists { existing }`; a journal is refused; `rename_or_merge` with `OnExisting::MergeInto` turns that refusal into `merge_pages`. Callers project `RenameReport::touched_pages`, then remove `stale_projection` | `outl_actions::rename_page` / `rename_or_merge` / `OnExisting` / `RenameOutcome` / `RenameReport` | `crates/outl-actions/src/page_rename.rs` |
| Rewrite every mention of a page (`[[Name]]`, `[[@Name]]`, `#tag`) so it names another, one `Op::Edit` per block; never touches code, fences, link text, block refs or namespace children; **the single owner of "what is a mention of page X"** for rename and merge, so never write a second page-name matcher | `outl_actions::link_rewrite::rewrite_mentions` / `rewrite_text` / `PageNames` / `LinkRewriteReport` / `SkippedRef` | `crates/outl-actions/src/link_rewrite.rs` |
| List the `alias::` names of a page that another live page already answers to (inert for navigation and backlinks); asks `PageClaims::shadowed_by`, the same predicate the backlink index uses | `outl_actions::alias_conflicts` / `AliasConflict` | `crates/outl-actions/src/alias_conflicts.rs` |
| The nouns a rename / merge summary counts (`block`, `nested-page link`, `property conflict`) and the two halves of a link rewrite worded once, so the TUI, both apps and `outl page merge` name one fact one way. `rewritten_blocks` is counted in **blocks**, never links, because one block can carry several mentions. `@outl/shared/pages/rename-merge` is a declared mirror, pinned from Rust by `the_shared_frontend_copy_counts_the_same_things` | `outl_actions::page_summary::rewrite_parts` / `Noun` / `BLOCK` / `NESTED_PAGE_LINK` / `PROPERTY_CONFLICT` | `crates/outl-actions/src/page_summary.rs` |
| Repair journal titles doubled by concurrent offline creation (two devices minted the same deterministic root and each wrote the slug into the root's Yrs text, so the concurrent inserts concatenated into `"2026-06-252026-06-25"`; clears the text via `Op::Edit` so the title falls back to the slug; idempotent, journal-only) | `outl_actions::repair_doubled_journal_titles` (impl `outl_actions::page_repair_titles`) | `crates/outl-actions/src/page_repair_titles.rs` |
| Delete a page (move root to `NodeId::trash()` via one `Op::Move`; whole subtree travels with it; returns `PageMeta` so callers can drop projections + navigate away; `ActionError::PageNotFound` when the slug doesn't resolve) | `outl_actions::page::delete` (re-exported as `outl_actions::delete_page`) | `crates/outl-actions/src/page.rs` |
| Remove a page's `.md` + `.outl` from disk (the inverse of `apply_page_md_with_sidecar`; idempotent on missing files; pairs with `page::delete`) | `outl_actions::journal::remove_page_projection` (re-exported at crate root) | `crates/outl-actions/src/journal/paths.rs` |
| Open-or-create a page from a **human-typed name** (slugifies + keeps original as title, used when a `[[ref]]` / `#tag` / picker query may not be a valid slug) | `outl_actions::resolve::open_or_create_by_name` | `crates/outl-actions/src/resolve.rs` |
| Open-or-create whatever a **user-typed ref target** points at (date → journal, else literal/slugified/title match → existing page, else create) — handles `@`-prefixed mentions by stripping the `@` and marking new pages as `type:: person`; the one decision tree so frontend regex and backend parser cannot drift on `[[2026-13-01]]` or `[[@avelino]]` | `outl_actions::resolve::open_or_create_by_ref` | `crates/outl-actions/src/resolve.rs` |
| Search pages typed `type:: person`, ranked through the shared page ranker `outl_md::search::rank_pages` (every word, any order, case-insensitive; powers the `@` mention autocomplete in every client) | `outl_actions::person::search_persons` | `crates/outl-actions/src/person.rs` |
| Search page names (title, slug, aliases) over `PageMeta` for the desktop and mobile switchers: the `PageNamed` adapter plus the result cap, so no client grows a scorer of its own | `outl_actions::page_search::PAGE_SEARCH_LIMIT`, `impl PageNamed for PageMeta` | `crates/outl-actions/src/page_search.rs` |
| Read / write a property on a page (or any node). `None` removes the key (`Op::SetProp` with no value). `Text("")` stores an empty string; the markdown projection writes it as a bare `key::`. CLI, MCP and batch `page prop set` map a blank value to `None` | `outl_actions::page::read_text_prop` / `set_property` | `crates/outl-actions/src/page.rs` |
| Toggle the `pinned::` page property (already an `Op::SetProp`, converges via the op log per root `CLAUDE.md` invariant 7); refuses journal pages (`ActionError::CannotPinJournal`), returns the new pinned state | `outl_actions::page::toggle_pin` | `crates/outl-actions/src/page.rs` |
| Import an **external** `.md` / `.txt` the OS handed a client ("Open With → outl") as a page under the `open-in/` namespace. Three pieces: `read_source` (extension + size + UTF-8 refusals, worded once), `resolve_target` (the internal `page-source::` lookup, never rendered into the `.md` that makes re-opening a file *navigate* instead of importing a duplicate, and keeps two same-named files apart), `import_into` (create + `paste_markdown` + the `[[ref]]` into today's journal, returning `ImportOutcome { page, journal }` so the caller projects both). The namespace is a **title**, so the slug stays one path component and `open-in` becomes a real parent page | `outl_actions::open_with::{read_source, resolve_target, import_into, OpenWithTarget, is_supported, OPEN_WITH_NAMESPACE, SOURCE_KEY, SUPPORTED_EXTENSIONS, MAX_IMPORT_BYTES}` | `crates/outl-actions/src/open_with.rs` |
| Migrate pre-page-model blocks under today's journal (run on boot) | `outl_actions::page::migrate_legacy_into_today` | `crates/outl-actions/src/page.rs` |
| Open / create the journal for a specific date or today | `outl_actions::page::open_journal` / `open_today` | `crates/outl-actions/src/page.rs` |
| Journal date labels & day arithmetic (slug ↔ date (plus a strict canonical-`YYYY-MM-DD` parse), title, `[[YYYY-MM-DD]]` ref, prev/next day) | `outl_actions::dates::journal_slug` / `journal_title` / `journal_ref` / `date_from_slug` / `iso_date_from_slug` / `previous_journal_date` / `next_journal_date` | `crates/outl-actions/src/dates.rs` |
| Today's journal date in the configured timezone (delegates to `clock`) | `outl_actions::page::today` | `crates/outl-actions/src/page.rs` |
| Week arithmetic — ISO-week tag (`#2026-W22`, `%G`-correct at year boundaries) and "days until next `<weekday>`" (same weekday → 7, never 0) | `outl_actions::dates::week_tag` / `days_until_next_weekday` | `crates/outl-actions/src/dates.rs` |
| Current date / time in the user's configured timezone (`[calendar] timezone`, DST-aware via chrono-tz; OS local when unset). Call `init` once per client at boot; `page::today` delegates here, so use `now_local` / `today` instead of `chrono::Local::now()` (issue #107) | `outl_actions::clock::init` / `now_local` / `today` | `crates/outl-actions/src/clock.rs` |
| Parse a **human-typed date** in any supported spelling (`2026-04-22`, `2026/04/22`, `22/04/2026`, Roam's `April 22nd, 2026`, `Sept 3rd, 2025`, `22 April 2026`) into a `NaiveDate`, or into the ISO label outl uses for journal slugs / `[[date]]` refs — the one owner of the ordinal-stripping logic that used to be copied in four places (paste normalization, `outl daily`, `outl import`, Obsidian frontmatter). `parse_date_arg` layers **relative offsets** (`+3d`, `-2w`, `+1m`, bare `5d`) on top for slash-command / CLI arguments | `outl_actions::dates::parse_flexible_date` / `parse_date_label` / `parse_date_arg` | `crates/outl-actions/src/dates.rs` |
| The **text-inserting slash commands** (`/date-today`, `/iso-date-today`, `/time-now`, `/datetime-now`, `/week-num`, `/date-next-<weekday>`, `/date`) — nineteen entries carrying a name, aliases, a description and the string each produces. `resolve` takes `now` as a parameter, so every case is testable against a fixed instant; `needs_args` is a real filter, and `picks_date` names the one argument a picker can collect (only `/date`, a day). A client lists a row when `!needs_args() || picks_date()` **and it has a picker**, which every client now does. A typed offset (`+3d`) is TUI-only. This lived in nineteen `SlashCommand` structs inside `outl-tui`, which made the terminal the owner of *what `/date-today` inserts* and left every GUI with nothing to type | `outl_actions::insert::ALL` / `resolve` / `resolve_named` / `find` / `InsertCommand` (`needs_args` / `picks_date`) / `InsertError` / `DATE_USAGE` | `crates/outl-actions/src/insert.rs` |
| The `/date` picker's arithmetic: move the highlighted day by days, months (day clamped to the target month's last, overflow returns the cursor unchanged) or back to today, and lay a month out as whole weeks (4 to 6 rows, `None` for blank cells) from a given first weekday. Owns no key map and no string: keys are each client's chrome, the inserted text is `insert::resolve_named`. TS mirror `stepSlug` / `monthGrid` (`@outl/shared/date-picker`), pinned by `tests/fixtures/date_picker_cases.json` because chrono and JS `Date` clamp a month differently | `outl_actions::date_picker::step` / `month_grid` / `PickMove` | `crates/outl-actions/src/date_picker.rs` |
| Parse an `outl://` deep link URL into a navigation target (one parser, every GUI client routes the result to its own `open_*` command — never reparse per client) | `outl_actions::parse_deep_link` / `DeepLinkTarget` / `DeepLinkError` / `DEEP_LINK_SCHEME` | `crates/outl-actions/src/deeplink.rs` |
| Filesystem paths for journals / pages / a specific page | `outl_actions::journal::journals_dir` / `pages_dir` / `page_md_path` | `crates/outl-actions/src/journal/paths.rs` |
| Render a page node out to `.md` | `outl_actions::journal::render_page_md` | `crates/outl-actions/src/journal/render.rs` |
| Apply an edited `.md` back into the workspace (with / without sidecar) | `outl_actions::journal::apply_page_md` / `apply_page_md_with_sidecar` | `crates/outl-actions/src/journal/apply.rs` |
| Project a page after a **mutation** without deleting content the op log never saw — the post-mutation counterpart to `_if_stale`, which only guards read paths. A per-page advisory lock spans the disk/sidecar check and atomic write, so concurrent outl writers cannot change the file between authorization and rename. Every GUI write path routes through it (`ProjectionWriter`, block move, template instantiate); refusing returns `PageMarkdownAheadOfLog` and the edit stays safe in the op log. **The CLI/MCP write paths (`outl page update`, `outl block append`, …) route through it too** (RFC 0255) — before this they used the unconditional `apply_page_md_with_sidecar`, so a frozen page's unlogged lines were silently deleted rather than refused | `outl_actions::apply_page_md_with_sidecar_guarded` | `crates/outl-actions/src/journal/apply.rs` |
| The recovery command for `ActionError::PageMarkdownAheadOfLog`, as one constant so the variant's own `Display`, `outl doctor`'s listing, and the MCP's structured refusal (`error.data.recovery_command`) can't quote three different spellings of the same command | `outl_actions::error::AHEAD_OF_LOG_RECOVERY_COMMAND` | `crates/outl-actions/src/error.rs` |
| Apply every page's `.md` + sidecar to disk in one pass, using the post-mutation ahead-of-log guard for each page; continues after independent failures and returns `ProjectionSweep { written, failures }` | `outl_actions::journal::apply_all_pages_md` | `crates/outl-actions/src/journal/apply.rs` |
| Run a closure that mutates a page's `.md` (read → modify → write atomically) | `outl_actions::journal::mutate_page_md` | `crates/outl-actions/src/journal/mutate.rs` |
| Atomic `.md` write (crash-safe, wraps `outl_md::atomic::write_atomic`) | `outl_actions::journal::write_md_atomic` | `crates/outl-actions/src/journal/paths.rs` |
| Decide whether re-projecting a `.md` would delete content the op log never saw (multiset of content lines, whitespace-insensitive — **the** owner of that verdict, so the doctor's read-only listing and `--repair` cannot disagree). Owned by `outl-md` (it is also `reconcile_md`'s producer-side check); re-exported here so every existing `outl_actions::` path resolves | `outl_actions::content_lines_missing_from` (→ `outl_md::unlogged::content_lines_missing_from`) | `crates/outl-md/src/unlogged.rs` |
| **Classify every page's `.md` against the op log** (read-only) — the selector the `tree → .md` direction never had. One exhaustive `PageProjectionState`, so the doctor's listing and the executor cannot disagree about which pages are safe; `SidecarCannotAnswer` is its own state rather than ordinary staleness, which is what stopped a pre-0.11 sidecar being offered as repairable work the write pass then silently skipped | `outl_actions::journal::survey_page_projections` → `PageProjection` / `PageProjectionState` | `crates/outl-actions/src/journal/survey/mod.rs` |
| **Execute that direction** — re-project every page whose rewrite removes **nothing** from disk, hand each candidate back to `apply_page_md_with_sidecar_if_stale` (still the authority; the survey only selects). A page that would remove content lines is `withheld` for `outl doctor --repair`, which backs up first and applies volume ceilings — a background pass that deletes is one that needs an undo, and that command already has it. The same gate makes a **torn op log** safe without this code knowing anything about op-log health: a truncated replay renders *less* than disk holds, so every page it touches is withheld. Run by `outl serve` after its initial scan and after each peer-ops reload (throttled 30s); `serve --no-watch` deliberately does not sweep | `outl_actions::journal::reproject_stale_pages` → `ReprojectionSweep` / `WithheldPage` / `UnreadablePage` | `crates/outl-actions/src/journal/survey/sweep.rs` |
| Decide whether the sidecar you are about to pass to the verdict above can answer it at all — `false` for a pre-0.11 sidecar whose entries all carry `text: ""`. An empty verdict from a reference that cannot answer is not "nothing at risk", so a caller that skips this reads "I could not check" as permission to write. Same owner, same crate, re-exported for the same reason | `outl_actions::sidecar_can_answer` (→ `outl_md::unlogged::sidecar_can_answer`) | `crates/outl-md/src/unlogged.rs` |
| **Decide whether that sidecar can vouch for the bytes currently on disk**: the sidecar-capability gate, with `sidecar_can_answer` as one arm. **Not the whole verdict on its own**: it returns `true` for any answerable sidecar, even over text the log never saw, so a writer must still refuse when `content_lines_missing_from` returns a non-empty line and when `frontmatter_lines_missing_from` is non-zero (`journal::guard`'s `unlogged_content_error` / `frontmatter_loss_error` phrase both). Gating on the arm alone refuses a page with nothing to lose, and `Ok(None)` reads as success all the way to the view ([#332](https://github.com/outlmd/outl/issues/332)) | `outl_actions::sidecar_can_vouch_for` (→ `outl_md::unlogged::sidecar_can_vouch_for`) | `crates/outl-md/src/unlogged.rs` |
| Scan the materialized tree for a block whose current text is a proper prefix of an earlier `Op::Edit` revision — i.e. a truncating edit and the dropped tail is still reconstructible from the append-only log | `outl_actions::scan_truncated_blocks` → `TruncatedBlock` | `crates/outl-actions/src/recover.rs` |
| Write a recovered revision back as a **new** `Op::Edit` (never a log rewrite); refuses when the block changed since the scan, so the write stays additive | `outl_actions::restore_truncated_block` | `crates/outl-actions/src/recover.rs` |
| Per-surface catalog of which write-refusal (today: `PageMarkdownAheadOfLog`) is explained on which of the five surfaces (TUI/Desktop/Mobile/CLI/MCP) — exhaustive `match`, mirrors `outl_shortcuts::support`'s `(Action, Client)` mechanism but deliberately its own type rather than an extension of `Client` (three members, outline-drawing clients only). Generates `docs/clients.md`'s "Surfacing a page that stopped syncing" table (RFC 0255) | `outl_actions::refusal::{Refusal, Surface, Support, SurfaceSupport, refusal_support}` | `crates/outl-actions/src/refusal/mod.rs` |
| The words every **Rust** surface uses for `PageMarkdownAheadOfLog` — title, body (counts taken off the `ActionError`, never recounted), sample, a **surface-specific** `action` (a phone has no `outl` binary, so it is sent to a computer) and the one recovery command, plus `one_line()` for a status line or toast so a client never joins the fields itself. `@outl/shared`'s `aheadOfLogNotice` is a declared mirror, pinned across the boundary | `outl_actions::refusal::{ahead_of_log_notice, AheadOfLogNotice}` | `crates/outl-actions/src/refusal/mod.rs` |
| **What a user can do about a trash refusal, in the words of the surface that refused.** Keyed on the *way out* (`Remedy`: move a block out of the trash, check the op log's health, read a trashed subtree) rather than on the refusal, because four refusals share three ways out and a per-refusal table would declare one answer twice. `remedy_action` is exhaustive over (`Remedy`, `Surface`), so a new way out does not compile until all five surfaces declare it; `trash_refusal_text` owns the join. `ActionError`'s `Display` keeps the diagnosis only — the strings it replaced told a desktop user to run `outl doctor` and `outl block tree <ULID>` | `outl_actions::refusal::{Remedy, RemedyAction, remedy_for, remedy_action, trash_refusal_text}` | `crates/outl-actions/src/refusal/trash.rs` |
| **The sentence for a backlink write whose block is no longer live**, which is reachable from an ordinary state: the backlink index is built from disk, so a row outlives a peer's delete of the block it names. Two causes (deleted — the record is still under the trash — versus not found, which a transient id and an undelivered block cannot be told apart from) times two **costs**: a text edit loses the user's keystrokes (`stale_backlink_block_text`), a chord typed nothing and only failed to land (`stale_backlink_block_unchanged_text`). The cost half is why there are two pairs rather than one — telling a user their text was not saved when they pressed `Ctrl+T` names a loss that did not happen. The `_refusal` forms read the cause off the tree so no caller asks it itself | `outl_actions::refusal::{stale_backlink_block_text, stale_backlink_block_refusal, stale_backlink_block_unchanged_text, stale_backlink_block_unchanged_refusal}` | `crates/outl-actions/src/refusal/backlink_edit.rs` |
| **Which journal days exist, newest first, strictly before a date** (written content only, one tree pass, read-only). The continuous journal's spine; `journal_roots` resolves slugs to roots in the same pass | `outl_actions::{journal_spine, journal_roots}` | `crates/outl-actions/src/journal_stream.rs` |
| **The next journal day from a date in a direction** for keyboard crossing: older with content, newer up to `upto`, which is always reachable even when empty. A press at the anchor answers without scanning | `outl_actions::journal_neighbour` | `crates/outl-actions/src/journal_stream.rs` |
| **Project several pages' outlines in one pass**, capped per page, with the count the cap left out. A folded block costs one row, not its subtree. `project_outlines_with_page_props` also returns each page's own properties off the same single property pass (`ProjectedPage`), so a batch never pays `page_properties` once per day | `outl_actions::{project_outlines_with_page_props, ProjectedPage}` | `crates/outl-actions/src/outline/batch.rs` |

---

## 3. Backlinks (outl-actions::backlinks)

| Intent | Use this | File |
|---|---|---|
| Extract `[[ref]]` tokens out of a block's text — **`outl_md::inline::tokenize` filtered to `PageRef`**, so a ref inside a `` `code` `` span is not one, `[[` and `]]` may not straddle a newline, and `[[a [[b]] ]]` names the page the renderer draws. Emphasis wrappers stay transparent (`**[[topic]]**` is a reference) because they carry recursively tokenized contents. It was a raw byte scan until it wasn't: that made it the only one of the workspace's four `[[ref]]` readers blind to the grammar, and it disagreed with the `#tag` channel *inside the same block* | `outl_actions::mentions::extract_refs` (re-exported as `outl_actions::backlinks::extract_refs`) | `crates/outl-actions/src/mentions.rs` |
| Every `[[ref]]` **and** `#tag` a block mentions, from one walk over one tokenization — the single owner of "what counts as a mention" for the backlink index and for a reminder's `[[YYYY-MM-DD]]` anchor | `outl_actions::mentions::extract_refs_and_tags` (crate-private) | `crates/outl-actions/src/mentions.rs` |
| Backlink DTO returned by the queries below (carries `ancestors: Vec<BacklinkCrumb>` — root-first ancestor chain of the citing block, excluding the page root, empty when the block sits at root level) | `outl_actions::backlinks::Backlink` | `crates/outl-actions/src/backlinks.rs` |
| One breadcrumb entry in `Backlink::ancestors` (text with the TODO/DONE prefix stripped, plus its inline `tokens` — the trail is rendered, not drawn as source) | `outl_actions::BacklinkCrumb` | `crates/outl-actions/src/backlinks.rs` |
| Drop a `Backlink`'s source subtree (children), keeping the leaf (text, tokens, todo, properties) + `ancestors`. What the GUI wire does for the **namespace-mention** set, whose rows are text-only and read-only; a direct hit keeps its children (`with_children`) | `outl_actions::Backlink::into_shallow` | `crates/outl-actions/src/backlinks.rs` |
| **Attach a subtree to a `Backlink`** — the single owner of "this citing block has children". A deep copy, so call it after every lock is released and before `sort_backlinks` moves the backlinks. Takes the `&[OutlineNode]` that `BacklinkIndex::subtree` hands out | `outl_actions::Backlink::with_children` | `crates/outl-actions/src/backlinks.rs` |
| Walk every backlink for a target / a `PageMeta` — one-shot convenience: builds a fresh `BacklinkIndex` and looks it up, fine for a single call (CLI, tests) but pays the `O(blocks)` build every time | `outl_actions::backlinks::backlinks_for_target` / `backlinks_for_page` | `crates/outl-actions/src/backlinks.rs` |
| Pre-computed inverted backlinks index (`target key -> referencing blocks`) — build once (`O(blocks)`, off the input path / a background thread) then look a page's backlinks up in `O(refs)`; `for_page` / `for_target` / `count_for_page` (no-clone count) / `len` / `is_empty`. A long-lived client (TUI, desktop, mobile) should hold one of these instead of calling `backlinks_for_page` per navigation | `outl_actions::BacklinkIndex` | `crates/outl-actions/src/backlinks_index.rs` |
| A citing block's children (capped at `SUBTREE_MAX_DEPTH`) from the **from-disk** index: one hash lookup and a refcount bump, so it is safe per hit under a lock. `None` for a leaf, an unknown id, and every hit of an index built from the workspace (CLI / MCP stay shallow on purpose, #179) | `outl_actions::BacklinkIndex::subtree` | `crates/outl-actions/src/backlinks_index.rs` |
| **How deep a borrowed subtree is carried** — the cap (`4`) shared by an embed and a backlink row's children, plus its two appliers: `truncate_children_depth` (in place) and `clone_capped` (a copy that never clones the levels it drops). Rust owner of the depth the frontend's `EmbeddedSubtree` `MAX_DEPTH` and the TUI's `EMBED_MAX_DEPTH` mirror | `outl_actions::SUBTREE_MAX_DEPTH` / `truncate_children_depth` / `clone_capped` | `crates/outl-actions/src/outline_subtree.rs` |
| Build the backlinks index from the `.md` files **on disk** — the client-facing builder. Touches no `Workspace`, holds no lock, `Send`; use this from every client. Building it from the in-memory workspace instead (`Workspace::block_text` per block) forces a lazy-boot vault (#179) to materialize entirely and holds the workspace lock across the walk — the "opening the journal / pressing Esc freezes" regression | `outl_actions::build_backlink_index_from_disk` | `crates/outl-actions/src/backlinks_index.rs` |
| Build the backlinks index from an in-memory `Workspace` — **one-shot wrappers only** (`backlinks_for_page` / `backlinks_for_target`, CLI/tests with no `.md` on disk); do not call this from a client's index-rebuild path, use `build_backlink_index_from_disk` instead | `outl_actions::build_backlink_index` | `crates/outl-actions/src/backlinks_index.rs` |
| Derive the whole `WorkspaceIndex` from the op-log tree instead of walking `.md` — for **short-lived one-shot readers only** (`outl search`, `outl backlinks`, an MCP tool call). Not faster than the disk build (measured 650 ms → 655 ms on 2,835 pages); what it buys is the op log as the source of truth and immunity to the disk path's positional sidecar skip. **Never call it from a path that holds a client's workspace mutex** — it reads `block_text` per node, the lazy-boot materialization that froze the app (#179), which is why every GUI exec path uses `WorkspaceIndex::build` instead | `outl_actions::index::derive` | `crates/outl-actions/src/index.rs` |
| Pick the one page root that represents a slug when split-brain left several — `page_id_from_slug` if present, else smallest `NodeId`. The single owner of that tie-break; `find_by_slug` and the index derivation both ask it rather than keeping a copy | `outl_actions::page::canonical_root_for_slug` | `crates/outl-actions/src/page.rs` |
| Build the `parent -> children` map once for a full-workspace traversal, when you are projecting the whole workspace by hand (`index::derive`, `build_backlink_index`). **No longer needed for `walk_subtree` / `project_outline`** — those build a scoped index themselves as of this branch. Still required for a hand-rolled whole-tree walk, since `children_of` rescans every node per call | `outl_actions::build_children_index` | `crates/outl-actions/src/backlinks_index.rs` |
| Scoped `parent -> children` index for one subtree — one `iter_nodes` scan per level of *depth* rather than per *node*, and the thing `walk_subtree` / `project_outline` use. **Prefer this over the whole-workspace map for anything per-page**: the global map costs ~5 ms at 64k nodes and a page walk cannot amortize it, so using it per page is *slower* than the quadratic it replaces | `outl_actions::tree::children_index` (unordered opt-out: `children_index_unordered`) | `crates/outl-actions/src/tree/children.rs` |
| The `(position, then NodeId)` sibling total order — the single owner. Convergence-critical: tied `Fractional`s were `HashMap`-iteration-dependent before this branch. Pinned by `tests/tree_walk_order.rs`, including a differential walk against a `children_of` reference | `outl_actions::tree::sort_siblings` | `crates/outl-actions/src/tree/children.rs` |
| Order a backlinks list chronologically (group-stable by source page, newest- or oldest-first; drives the issue-#142 direction toggle on every client) | `outl_actions::sort_backlinks` | `crates/outl-actions/src/backlinks_sort.rs` |
| What a cross-page backlink write computes its result **from**, which is the one question the ahead-of-log gate turns on: `Structural` (an `Op::Move` / `Op::Create` naming a node — reads no text, converges whatever the local `.md` says), `MarkerFromLoggedText` (`toggle_todo` / `mark_done` read the logged text, move a marker on it and write it back — the one shape a later notice cannot repair, so the one that is refused), `TypedText` (the user supplied the whole text having seen the **logged** text, so there is nothing to protect). **The classification and its answer, not a gesture vocabulary**: each client maps its own gestures onto it with an exhaustive `match` and asks `computed_from_the_logged_text`. The predicate was implemented twice under that name, in two crates, and a drift means one client refusing an operation the other performs | `outl_actions::CrossPageWrite` | `crates/outl-actions/src/backlinks_write.rs` |
| Give an ingested page back the namespaced `title::` it never got (issue 275). `outl_actions::namespace` reads the hierarchy off the title, and a page that arrived as a `.md` has none — so the nested-pages section rendered empty on an imported graph. The namespaced names are still spelled in the **mentions** (`[[buser/tech/data]]`), and `slugify` maps them onto exactly the slug the ingested page carries, so the repair is a join, not a guess. Idempotent; refuses a page that already has a title, a slug two spellings claim (reported in `ambiguous`), and every journal. Measured on a real 2,575-page workspace: 1 → 100 nested pages, 175 titles recovered, 3 ambiguities reported | `outl_actions::repair_namespaced_titles` → `NamespaceTitleRepair` | `crates/outl-actions/src/page_repair_namespaces.rs` |
| Split a page's backlinks by **how they reached it**: the blocks that name it, and the blocks that only mention a descendant (`#os/linux` arriving at `os`). The second set has no natural size — `buser` names 448 sources and collects 3,221 more — so a client renders it as its own collapsed section and caps what it ships. A block doing both belongs to `direct` | `outl_actions::BacklinkIndex::for_page_split` → `SplitBacklinks` | `crates/outl-actions/src/backlinks_index.rs` |
| **The page graph** — every page a node, every page that mentions another an edge, folded out of an already-built `BacklinkIndex` with no `Workspace` and no new `O(total ops)` pass. `weight` counts distinct citing blocks, `tag_only` is true when no block used `[[ref]]`, `node.tag` (a tag page) is decided here and not in a client, `degree` counts distinct neighbours. Self-mentions, dangling targets, namespace-only and template mentions make no edge. Nodes sorted by slug, edges by `(source, target)`. Pinned against `for_page_split` by `tests/graph_edges_property.rs` | `outl_actions::BacklinkIndex::page_graph` → `PageGraph { nodes: Vec<GraphNode>, edges: Vec<GraphEdge> }` | `crates/outl-actions/src/backlinks_index/graph.rs`, `crates/outl-actions/src/graph.rs` |
| The local graph: an undirected BFS from one slug, `depth` clamped to 1..=3, induced edges, indices remapped, global `degree` / `tag` kept so a node is the same size in both views. An unknown slug is an empty graph, never an error | `outl_actions::PageGraph::neighborhood` | `crates/outl-actions/src/graph.rs` |
| Hide journal pages and their edges, keeping one slug (the focus). Run **before** `neighborhood`, never after, so the walk never hops through a hidden journal | `outl_actions::PageGraph::without_journals` | `crates/outl-actions/src/graph.rs` |
| The names a page answers to (slug, title, live aliases, `@` forms, namespace keys) **without** a `Workspace` — the part of `keys_for_page` the graph shares with the backlinks panel, so the two cannot match mentions by different rules. `keys_for_page` is this plus the template arm | `outl_actions::backlinks_keys::name_keys_for_page` (crate-private) | `crates/outl-actions/src/backlinks_keys.rs` |
| Run a lookup against the **warm** backlink index slot: workspace → index lock order, 3 retries, the generation check, the projection wait, and the one-shot fallback for a host without a slot. The single owner of that dance, shared by `page_backlinks` and `graph_snapshot` | `outl_tauri_shared::commands::page_backlinks::with_backlink_index` (crate-private) | `crates/outl-tauri-shared/src/commands/page_backlinks.rs` |
| Every page nested under a namespaced title — `os` → `os/linux`, `os/linux/debian` — title-sorted, each row carrying its `depth` (1 = direct child) and `label` (the trailing segment). **Derived from the `title`, never the slug**: `slugify` folds `/` to `-` because a slug is one path component, so the `/` a user typed survives only in the title. Comparison is per-segment and slugified, so `OS/Linux` matches `os` and `oscar/wilde` does not | `outl_actions::namespace_descendants` (`namespace::descendants`) | `crates/outl-actions/src/namespace.rs` |
| Split a namespaced name into segments, or into its proper ancestors (`os/linux/debian` → `["os", "os/linux"]`). The ancestor list is what the backlink index indexes a namespaced mention under, so `#os/linux` reaches the `os` page | `outl_actions::namespace::{segments, key, ancestors}` | `crates/outl-actions/src/namespace.rs` |
| One nested-page row on the wire (`{ page, depth, label }`), shared by the TUI section, the desktop / mobile `<NestedPages />`, and `PageBacklinks.namespace_children` | `outl_actions::NamespaceChild` | `crates/outl-actions/src/namespace.rs` |

---

## 4. Code-block execution (outl-actions::exec)

The **cross-client glue** every UI uses to wire a "run this fence" gesture (TUI `g x`, desktop `Cmd+Shift+X`, mobile long-press → "Run code") through to `outl-exec` and back.
`outl_actions::exec::run_code_block` is the **only** entry point a Tauri command / TUI action should call — never re-implement the flat-DFS walk, the `.md` path lookup, or the DTO shape per client.

| Intent | Use this | File |
|---|---|---|
| Resolve a `NodeId` to its flat DFS index inside an outline forest (the order `outl_exec::run_block_at_index` expects) | `outl_actions::flat_index_for_block` | `crates/outl-actions/src/outline.rs` |
| Orchestrate execution: walk DFS, resolve `.md` path, call `outl_exec::run_block_at_index`, build DTO | `outl_actions::exec::run_code_block` | `crates/outl-actions/src/exec.rs` |
| Serializable mirror of `outl_exec::ExecOutput` (stdout/stderr/duration_ms/exit) | `outl_actions::ExecOutputDto` | `crates/outl-actions/src/exec.rs` |
| Outcome shipped to the client (`language` + `result_ok` xor `error`; client adds the refreshed `view`) | `outl_actions::RunCodeBlockOutcome` | `crates/outl-actions/src/exec.rs` |

The runtime catalog (which languages are available) is selected by the **binary** that consumes this crate, via `outl-exec` features in its own `Cargo.toml`.
`outl-actions` itself depends on `outl-exec` with `default-features = false` so it doesn't drag `wasmtime` (Rust runtime) into the mobile IPA via the back door.

The `query` runtime (`outl_exec::runtimes::query`) is a special case: it returns `OutputFormat::Embeds` instead of `OutputFormat::Text`, so the orchestrator renders results as live `!((blk-XXXXXX))` embeds rather than a code-fence stdout dump.
It also overrides `Runtime::auto_run()` to return `true`, so query blocks always re-run on page load without needing the `auto-run::` property or manual `gx`.

The query engine also exposes a **structured API** for plugins and code that runs outside the ` ```query ` fence:

| Intent | Use this | File |
|---|---|---|
| Structured query from a `QueryParams` object (plugin-facing) | `outl_exec::run_query_structured` | `crates/outl-exec/src/runtimes/query/mod.rs` |
| DSL query from a string (user-facing) | `outl_exec::run_query_dsl` | `crates/outl-exec/src/runtimes/query/mod.rs` |
| Query parameters struct (status, tag, not_tag, prop, not_prop, kind, since, text, sort, limit) | `outl_exec::QueryParams` | `crates/outl-exec/src/runtimes/query/mod.rs` |
| Query result hit (handle, text, status, page) | `outl_exec::QueryHit` | `crates/outl-exec/src/runtimes/query/mod.rs` |

In JS code blocks, the same API is available as `outl.query({ status: "todo", … })`.

---

## 5. Undo / redo history (outl-actions::history)

Bounded snapshot stacks with vim semantics (a new edit clears redo) shared by GUI clients — the desktop's `Cmd+Z` / `Cmd+Shift+Z` ride these.
Restores route through `outl_md::reconcile_md`, so an undo is **new ops in the log**, never a rewrite (invariant #1 holds).
This is *not* per-keystroke undo inside an uncommitted draft — that belongs to the client's editor widget.

| Intent | Use this | File |
|---|---|---|
| Bounded undo / redo stacks over any snapshot type (`record` / `undo` / `redo` / `can_undo` / `can_redo` / `clear`) | `outl_actions::history::HistoryStacks` | `crates/outl-actions/src/history.rs` |
| Default per-stack bound (matches the TUI's session cap) | `outl_actions::DEFAULT_HISTORY_CAP` | `crates/outl-actions/src/history.rs` |
| Restore a page to a previously-rendered `.md` snapshot (write + reconcile → min ops through `Workspace::apply`) | `outl_actions::restore_page_md` | `crates/outl-actions/src/history.rs` |

### 5a. Navigation history (outl-actions::nav_history)

Browser-style back / forward stacks over visited locations (`[` / `]` on a page or a zoomed block; on a journal with no zoom they step days, `BracketWalk`).
The type is shared, the instance is per-client UI state, and it never touches the op log.
The TypeScript mirror is pinned to the Rust one by a shared scenario fixture.

| Intent | Use this | File |
|---|---|---|
| Back / forward stacks (`visit` / `back` / `forward` / `drop_back` / `drop_forward` / `can_back` / `can_forward` / `clear`) | `outl_actions::NavHistory` | `crates/outl-actions/src/nav_history.rs` |
| What `[` / `]` walk from here: days on a journal with no zoom, history anywhere else. TS mirror `bracketWalk`, pinned by `tests/fixtures/bracket_walk_cases.json` | `outl_actions::BracketWalk::at` | `crates/outl-actions/src/nav_history.rs` |
| Default per-stack bound | `outl_actions::DEFAULT_NAV_CAP` | `crates/outl-actions/src/nav_history.rs` |
| Same rule in the GUI clients (declared mirror, no Solid) | `createNavHistory` | `crates/outl-frontend-shared/src/navigation/nav-history.ts` |
| Record navigation by observing the location, coalesced per tick; back / forward with drop-on-failed-open | `createNavRecorder`, `NavLocation`, `navLocationEq` | `crates/outl-frontend-shared/src/navigation/nav-recorder.ts` |

---

## 5b. Page history (outl-actions::timeline)

What the op log says happened to a page: what changed, when, by whom, and the text on either side.
**Read-only** — restoring a revision is `outl_actions::recover`'s job for the one case with a proven-safe (strictly additive) rule; a general restore needs its own safety argument and does not exist yet.

Not the same past as section 5. `history` is this session's undo stack; this is every device's, from the beginning of the workspace.

Two rules the module owns, so no client re-decides them:

- **Which blocks are the page's** — the live subtree *plus* everything deleted out of it. A history that omits deletions answers "what changed" with everything except the change people open a history to find. A block moved to another page goes with it; `block_timeline` follows a block regardless of where it has lived.
- **What is not an event** — `Op::SetCollapsed` and `Op::SnoozeRemind` (view state and reminder bookkeeping), `page-slug` / `page-kind` writes, an `Op::Edit` that re-emitted a block's existing text, and a re-emitted `Create` / `Move` that changed nothing. A reconcile produces all four in volume; reporting them buries the real changes.

**Never read `Move.old_parent` from storage.** `do_op` fills it on the copy that reaches the in-memory log, but `Workspace::apply` persists the caller's original — 99% of the `Move` ops in the reference workspace say `root` no matter where the block was. The parent trail is folded from `Create.parent` / `Move.new_parent`, which are the op's own effect.

That fold has **one owner**, `outl_actions::trash::parent_at_deletion` (section 5c), which `came_from` calls. It used to be a second copy living here, and the copy answered with the *first* page a block was ever deleted from — wrong the moment a block can be restored and deleted somewhere else.

| Intent | Use this | File |
|---|---|---|
| Every change to a page, newest first, capped at `limit` (the **count** is never capped — `total` + `truncated()` let a listing say what it left out) | `outl_actions::page_timeline` → `PageTimeline` | `crates/outl-actions/src/timeline.rs` |
| Every change to one block, following it across pages | `outl_actions::block_timeline` → `Vec<TimelineEvent>` | `crates/outl-actions/src/timeline.rs` |
| The change itself (`Created` / `Edited` / `Deleted` / `Restored` / `Moved` / `PropertySet`) | `outl_actions::Change` | `crates/outl-actions/src/timeline.rs` |

---

## 5c. Trash (outl-actions::trash)

Delete is `Move(node, TRASH_ROOT)` (root invariant 6), so a deleted block is still in the tree, parked under a sentinel nothing renders. This module is the reading half: what is in there, and how to put one back.

Two rules the module owns:

- **Where a block came from** is folded from the op log, never read off `Move.old_parent` (see 5b). `parent_at_deletion` is the single owner of that fold — `timeline::came_from` calls it rather than keeping its own. It answers with the parent the block left **last**, which differs from "the first page it was deleted from" once a block can be restored and deleted again.
- **Whether a restore would work** is `refusal_for`, asked by both `restore` and `list`. A listing that decided this for itself would drift towards offering the user an action that then fails.

A restored block comes back as the **last child** of that parent, not in the slot it held: `Move.old_position` carries the same "local derivation, undo-only" caveat as `old_parent`.

Restoring a **page** is deliberately absent. It needs a re-projected `.md` on top of the `Move`, and on the reference workspace 16 of 18 deleted pages have their slug taken by a live page — inventing a free one would make this module a second owner of the slug rule. `trash empty` is absent for a different reason: it is the only operation here that destroys, so it belongs with op-log compaction ([#110](https://github.com/outlmd/outl/issues/110)).

| Intent | Use this | File |
|---|---|---|
| Every top-level deletion, with preview, subtree size, page slug and why a restore would refuse | `outl_actions::trash::list` → `Vec<TrashEntry>` | `crates/outl-actions/src/trash.rs` |
| Put a deleted block back under the parent it was deleted from | `outl_actions::trash::restore` | `crates/outl-actions/src/trash.rs` |
| Whether a restore would refuse, and why (the single owner of that verdict) | `outl_actions::trash::refusal_for` → `Option<ActionError>` | `crates/outl-actions/src/trash.rs` |
| The parent a node sat under immediately before it was trashed | `outl_actions::trash::parent_at_deletion` | `crates/outl-actions/src/trash.rs` |
| The page a restore would land on, for a caller that must name one before mutating (asks `page_meta`, so a legacy non-page root child is `None` rather than a `NotInTree` projection) | `outl_actions::trash::landing_page` → `Option<NodeId>` | `crates/outl-actions/src/trash.rs` |

---

## 6. Templates

| Intent | Use this | File |
|---|---|---|
| List all template pages (any page with a non-empty `template::` property), sorted by name (each entry flags `duplicate` when another page shares its name) | `outl_actions::list_templates` → `TemplateEntry` | `crates/outl-actions/src/template/list.rs` |
| Resolve the page node for a `template:: <name>` (first in tree order; `tracing::warn!` on a name collision) | `outl_actions::template::list::find_template_by_name` | `crates/outl-actions/src/template/list.rs` |
| Instantiate (deep-copy) a structural template's subtree under a target block, with `{{token}}` substitution and `from-template::` traceability on each root clone | `outl_actions::instantiate_template` | `crates/outl-actions/src/template/instantiate.rs` |
| Resolve a callable template's code block (language, source, declared `params::`) | `outl_actions::resolve_call` → `CallResolution` | `crates/outl-actions/src/template/call.rs` |
| Parse a ` ```call:<name> ` block's `key: value` body into params | `outl_actions::parse_call_params` | `crates/outl-actions/src/template/call.rs` |
| The template name invoked by a ` ```call:<name> ` fence (inverse of the exec path's fence read; drives the backlinks traceability match) | `outl_actions::call_target_name` | `crates/outl-actions/src/template/call.rs` |
| Inject a `params` binding into a callable template's source (serde_json-escaped, language canonicalized via `outl_md::lang::canonical`, so quotes/newlines in a value can't break or inject into the generated program) | `outl_actions::inject_call_params` | `crates/outl-actions/src/template/call.rs` |
| Detect + parse a ` ```call:<name> ` block into `(name, params)` — the shared "is this a call invocation?" check every client uses before running normal exec | `outl_actions::parse_call_invocation` | `crates/outl-actions/src/template/run.rs` |
| Execute a callable template (resolve → inject params → run via a client `RuntimeRegistry` → write the `> **result:**` subtree). The single owner every client wraps for `call:` execution | `outl_actions::run_callable_block` | `crates/outl-actions/src/template/run.rs` |
| Template property key constant | `outl_actions::TEMPLATE_KEY` | `crates/outl-actions/src/template/mod.rs` |
| Traceability property key constant (set on structural-instance root blocks) | `outl_actions::FROM_TEMPLATE_KEY` | `crates/outl-actions/src/template/mod.rs` |
| Callable params key constant | `outl_actions::PARAMS_KEY` | `crates/outl-actions/src/template/mod.rs` |
| Reserved template name for the daily journal body — a page with `template:: journal` is auto-instantiated (untraced) into every fresh daily note | `outl_actions::JOURNAL_TEMPLATE_NAME` | `crates/outl-actions/src/template/mod.rs` |

---

## 7. Reminders (`remind::`)

Block-level notification rules.
The **schedule math has exactly one owner** — `outl_actions::reminders::next_fire_at`.
Every surface (TUI overlay, desktop panel, mobile sheet, each OS bridge) calls it; a second opinion in TS or Swift about when a reminder fires is drift that reaches the user before it reaches a test.
User-facing spec: [`reminders.md`](reminders.md).

| Intent | Use this | File |
|---|---|---|
| Property key that carries a reminder rule (don't hardcode `"remind"`) | `outl_md::REMIND_KEY` | `crates/outl-md/src/remind.rs` |
| Parse a `remind::` value into a rule + the warnings it triggered (never fails destructively — an unreadable rule just doesn't schedule) | `outl_md::parse_remind` → `RemindParse { rule: Option<RemindRule>, warnings }` | `crates/outl-md/src/remind.rs` |
| Write a rule back out in the grammar the parser reads (24h times, `until DONE` left implicit) — what an authoring picker turns its controls into, so no client re-spells the grammar | `outl_md::format_remind` | `crates/outl-md/src/remind.rs` |
| Pull the rule off a block's property list | `outl_md::rule_from_properties` | `crates/outl-md/src/remind.rs` |
| The parsed rule + its parts (`RemindAnchor::Now` / `At`, `RemindStop::Done` / `Time` / `Date`) | `outl_md::RemindRule` / `RemindAnchor` / `RemindStop` | `crates/outl-md/src/remind.rs` |
| Hard caps the parser enforces (1-minute interval floor, 10-fire ceiling) | `outl_md::MIN_INTERVAL_MINUTES` / `outl_md::MAX_FIRES_CAP` | `crates/outl-md/src/remind.rs` |
| **When does this rule next fire?** — pure, clock-free, takes `now` as a parameter. THE single owner | `outl_actions::next_fire_at` (+ `ReminderState`) | `crates/outl-actions/src/reminders/schedule.rs` |
| Every reminder in the workspace with its next fire resolved (reads pages from disk, consults the workspace only for the snooze table) | `outl_actions::scan_reminders` → `Vec<Reminder>` | `crates/outl-actions/src/reminders/scan.rs` |
| Device-local "already delivered" record the scan takes as input | `outl_actions::FiredLog` / `FiredRecord` | `crates/outl-actions/src/reminders/scan.rs` |
| Silence a block's reminder until an instant (writes `Op::SnoozeRemind`, so it converges to every device) | `outl_actions::snooze` / `snooze_until` | `crates/outl-actions/src/reminders/mod.rs` |
| Local wall clock ↔ epoch ms, resolved through the configured timezone (never `chrono::Local` directly) | `outl_actions::local_naive_to_epoch_ms` / `epoch_ms_to_local_naive` | `crates/outl-actions/src/reminders/mod.rs` |
| Read a block's converged snooze instant | `outl_core::tree::Tree::snoozed_until` / `snoozed_ids` | `crates/outl-core/src/tree/mod.rs` |
| Every node carrying a given property key, without a tree walk (the transpose of `properties_of`; `O(total properties)`, materializes no block text) | `outl_core::tree::Tree::nodes_with_property` | `crates/outl-core/src/tree/mod.rs` |
| Device-local delivery preferences (`enabled`, quiet hours as `(start, end)` minutes) | `outl_config::RemindersCfg` / `RemindersCfg::quiet_window` | `crates/outl-config/src/schema/schedule.rs` |
| Deliver what came due + update the device-local fired log (7-day TTL, `<root>/.outl/reminders-fired.json` — a dotfile so it never rides the sync surface). In `outl-actions` because **every** client delivers, the TUI included; behind the Tauri layer the TUI couldn't reach it | `outl_actions::take_due` (+ `load_fired_log` / `save_fired_log` / `fired_log_path` / `FIRED_TTL_DAYS`) | `crates/outl-actions/src/reminders/fired.rs` |
| Format "in 3h" / "tomorrow 09:00" and bucket a list Today / Tomorrow / This week / Later / Done (shared by both GUI clients) | `@outl/shared` `formatNextFire` / `groupReminders` | `crates/outl-frontend-shared/src/api/commands.ts` |

---

## 7b. Capture from outside the app (RFC 0363)

A line captured where outl is not on screen — an iOS widget, App Intent or share extension, an Android share target, widget or quick settings tile, `outl capture` and whatever a desktop user wires it into.

**No writer touches the workspace.** Each capture is one `<ULID>.json` file in an inbox, and `drain_capture_dir` is the only path from there into the op log (root `CLAUDE.md` invariant 7).
The block id **is** the capture's ULID, which is what makes a drain idempotent after a crash and what makes two devices draining the same synced file converge on one block.
The format has exactly one second implementation, `OutlKit/Capture/CaptureInbox.swift`, because an iOS extension cannot load this library; Android reaches these functions through JNI, so Kotlin holds no copy.
User-facing spec: [`client-outside-the-app.md` → Capturing from outside the app](client-outside-the-app.md#capturing-from-outside-the-app).

| Intent | Use this | File |
|---|---|---|
| Write one capture (create-temp, fsync, rename, so a drain sees a whole capture or none) | `outl_actions::capture::write_capture` | `crates/outl-actions/src/capture.rs` |
| Turn a share sheet's text + URL into the one line that goes in (newlines collapse; a capture is one block). THE single owner — mirrored only in `SharedLine.swift` | `outl_actions::capture::shared_line` | `crates/outl-actions/src/capture.rs` |
| The inbox a mobile shell exported (iOS App Group container, Android `filesDir`) | `outl_actions::capture::inbox_from_env` / `CAPTURE_INBOX_ENV` | `crates/outl-actions/src/capture.rs` |
| The workspace's own inbox, `<root>/.outl/captures` — what `outl capture` writes and every client with an open workspace drains | `outl_actions::capture::inbox_in_workspace` | `crates/outl-actions/src/capture.rs` |
| Everything waiting in an inbox, in capture order (a temp file is skipped, an unreadable one is counted and left) | `outl_actions::capture::pending_captures` → `(Vec<PendingCapture>, usize)` | `crates/outl-actions/src/capture.rs` |
| **Land every waiting capture and delete its file.** THE single owner of the drain *loop* — which captures are skipped, that a file goes only after its op, in what order. The per-capture step is a closure because the callers lock differently | `outl_actions::capture::drain_captures` → `DrainReport` (and `drain_capture_dir`, it against a `&mut Workspace`) | `crates/outl-actions/src/capture.rs` |
| The journal day a capture belongs to — the day it was **made**, in the configured timezone (so a 23:58 capture drained at 00:10 lands on the right day) | `outl_actions::capture::capture_day` | `crates/outl-actions/src/capture.rs` |
| Land one capture into a page (idempotent: a block already in the tree is left alone) | `outl_actions::capture::land_capture` / `capture_page` | `crates/outl-actions/src/capture.rs` |
| The same drain behind a Tauri command, over both inboxes, with the page projected | `outl_tauri_shared::capture_inbox::drain_capture_inbox` (`drain_capture_inbox` command) | `crates/outl-tauri-shared/src/capture_inbox.rs` |
| Drain on mount, on foreground, and when the native side says one arrived | `@outl/shared` `installForegroundRefresh` / `drainOnce` | `crates/outl-frontend-shared/src/capture/index.ts` |

---

## 8. Frontend shared primitives (`@outl/shared`)

The TS + Solid catalog's canonical home is the three `docs/frontend-shared-*.md` pages ([views](frontend-shared-views.md), [wire](frontend-shared-wire.md), [logic](frontend-shared-logic.md)); grep them together.
The rows below are the embed / block-ref pieces the desktop wires for issue #147, mirrored here so a `grep` for the reuse index finds them.

| Intent | Use this | File |
|---|---|---|
| Render inline markdown tokens to JSX; the `blockref` token (`((blk))` / `!((blk))`) resolves to the source block's text when `embeds` carries the handle (orphan = raw chip) | `<MarkdownInline embeds= … />` (`@outl/shared/markdown`) | `crates/outl-frontend-shared/src/markdown/MarkdownInline.tsx` |
| What a search box lists for a query, and in what order (pages, tasks, blocks, actions; `>` narrows to actions; `hidden` counts what a limit dropped). Chord-aware action rows stay in `outl-desktop`'s `paletteActions`. Action rows match through `@outl/shared/search` | `paletteResults` (`@outl/shared/palette`) | `crates/outl-frontend-shared/src/palette/index.ts` |
| What a reminder row says when its block has no text of its own (`remind:: 3pm` on an empty bullet), and the predicate that decides. One sentence for both GUI clients, and the one place whose test denies a wording claiming the block was deleted — it was not | `EMPTY_REMINDER_NOTICE` / `reminderHasText` (`@outl/shared/reminders`) | `crates/outl-frontend-shared/src/reminders/index.ts` |
| Section a task list by page — one heading per page, in order of first appearance, so a page whose rows are not contiguous still gets one section and keeps its place. Never ranks: the order arrives decided by `list_open_tasks`. Not in `api/overview.ts` beside `listOpenTasks`, because both clients mock that module wholesale in the very tests that render a grouped list | `groupTasksByPage` (`@outl/shared/tasks`) | `crates/outl-frontend-shared/src/tasks/index.ts` |
| What the inline `/` menu lists and how it ranks, on every GUI client: the row order, exact-id-first ranking, the `picks_date` row (`isDatePickRow`), and running `/template`, `/upload`, `/quote`. **Block a client that builds its `/` list by hand** | `buildSlashUniverse`, `rankSlashCommands`, `isDatePickRow`, `createNativeSlashOps` (`@outl/shared/slash`) | `crates/outl-frontend-shared/src/slash/` |
| The continuous journal's flow, shared by desktop and mobile: `createJournalStream` (spine, batches, LRU that never evicts a mounted day, `windowFor`, `spacerHeight`), the sentinel, `preserveScrollAnchor` (ignores sub-pixel drift), `findBlockAnchor` and the per-device on/off switch | `createJournalStream`, `observeSentinel`, `preserveScrollAnchor`, `streamEnabled` / `setStreamEnabled` (`@outl/shared/journal-stream`) | `crates/outl-frontend-shared/src/journal-stream/` |
| The two stream reads and their wire shape (`StreamDayReply`) | `journalSpine`, `journalStreamDays` (`@outl/shared/api/journal-stream`) | `crates/outl-frontend-shared/src/api/journal-stream.ts` |
| Resolve once the first content is painted, so deferred work starts after the first frame | `whenFirstContent` (`@outl/shared/boot`) | `crates/outl-frontend-shared/src/boot/index.ts` |
| Render an embed's subtree read-only — `↳`-nested, max depth 4 (mirrors the TUI's `emit_embedded_children`) | `<EmbeddedSubtree />` (`@outl/shared/markdown`) | `crates/outl-frontend-shared/src/markdown/EmbeddedSubtree.tsx` |
| The reply shape of `resolveEmbeds` (`{ handle, text, page_slug, status, children: BlockNode[] }`); `EmbedMap` is `Record<string, ResolvedBlock>` | `ResolvedBlock` (`@outl/shared/api/types`) | `crates/outl-frontend-shared/src/api/types.ts` |
| The handle **iff** a block is embed-only (a bare `!((blk))`), so a client knows to render `<EmbeddedSubtree />` below it | `embedOnlyHandle(tokens)` (`@outl/shared/outline`) | `crates/outl-frontend-shared/src/outline/index.ts` |
| Collect every blockref + embed handle in an outline (DFS) so a client resolves them in one `resolveEmbeds` round-trip | `collectBlockRefHandles(outline)` (`@outl/shared/outline`) | `crates/outl-frontend-shared/src/outline/index.ts` |
| Every block id a Visual/selection range covers, DFS visible order, top first — what every range op (indent, outdent, yank, delete) walks; moves narrow it to the roots with `rangeMoveTargets`, on **both** GUI clients. Returns `null` when an endpoint left the outline; that guard is the point, since `indexOf` gives `-1` and `slice(-1, …)` is the last block of the page rather than nothing. Was four inline copies (three desktop, one mobile) and three of them omitted the guard | `visibleRangeSlice(anchor, cursor, outline)` (`@outl/shared/outline`) | `crates/outl-frontend-shared/src/outline/index.ts` |
| Where an arrival from a backlink's breadcrumb lands, and whether a fold is in the way. `landingTarget(outline, crumbId, citingId)` is the single owner of the cascade (the crumb's id if it is on the page, else the citing block's parent, else `null`) and returns `{ target, unfoldFrom }`; `needsUnfold(outline, landing)` is true only when an ancestor of `unfoldFrom` is collapsed, so the `unfold_ancestors` IPC is skipped when nothing is | `landingTarget`, `needsUnfold`, `Landing` in `@outl/shared/outline` | `crates/outl-frontend-shared/src/outline/reveal.ts` |
| Which blocks a Visual range **move** acts on, in walk order. A range is a flat DFS slice, so it can hold a parent and its children, and moving each id one by one drags the children out of the parent. This returns the selection's roots (top-down for up, bottom-up for down), or `[]` when the roots do not share one parent, are not contiguous siblings, or already sit at the edge. Moves only: indent and outdent keep walking the raw slice, where a child is meant to be re-levelled. Desktop and mobile both call it | `rangeMoveTargets(ids, outline, dir)` (`@outl/shared/outline`) | `crates/outl-frontend-shared/src/outline/range-move.ts` |
| One block move in flight at a time. A held chord repeats faster than a move round-trip, and a move reads edges the previous one has not repainted. Runs the callback at once, drops every call that arrives while one is pending, and releases in `finally` so a rejected command cannot wedge it. Desktop shares one instance (`lib/move-gate.ts`) across the textarea, Normal and Visual; mobile keeps its own for the range toolbar | `createMoveGate()` (`@outl/shared/outline`) | `crates/outl-frontend-shared/src/outline/move-gate.ts` |
| Wire the Tauri webview's OS file drag-drop to a block-resolved handler; desktop and mobile both consume this so the drop geometry (physical→CSS pixels, `data-block-id` hit-test) can't drift | `installFileDrop(handlers)`, `physicalToCss`, `blockIdFromElement` / `blockIdAtPhysical`, `joinAssetMarkdowns`, `appendMarkdownToBlock` (`@outl/shared/drag-drop`) | `crates/outl-frontend-shared/src/drag-drop/index.ts` |
| Import a dropped file **without** creating a block, returning the ready-to-insert markdown link for the caller to splice at the drop target | `importAssetFile(sourcePath) → Promise<ImportedAsset>` (`@outl/shared/api/commands`) | `crates/outl-frontend-shared/src/api/commands.ts`; backend `import_asset_file` wraps `outl_actions::import_asset` ([Asset links](primitives-markdown.md#8-asset-links-outl-mdasset--outl-actionsasset)) |
| Render the "Nested pages" list — every page under the open page's namespace, indented by `depth`, one click opens it. Pure: the hierarchy arrives decided from `outl_actions::namespace`, so no client splits a title on `/` | `<NestedPages children= … onOpen= … />` (`@outl/shared/namespace`) | `crates/outl-frontend-shared/src/namespace/NestedPages.tsx` |
| **"Did the open page change?"** — a value-compared memo over one field of the page. Every client replaces the page object on *every* reply, mutations included, and `on()` compares nothing, so a tracked source read straight off it fires on each keystroke-commit. Bought by the desktop's backlinks section unmounting itself for an `O(blocks-in-workspace)` scan on every block created or deleted, and its sidebar rewriting `localStorage` synchronously on every commit. Not for an effect that must re-run on every reply and only behave differently on a real change | `createPageKey(page, select, equals?) → Accessor<K \| undefined>` (`@outl/shared/navigation`) | `crates/outl-frontend-shared/src/navigation/page-key.ts` |
| The source signal for a `pageBacklinks` resource: a value-compared `{ slug, title }` memo, because `namespace_children` hang off `title::` and a rename (`os-linux` → `os/linux`) changes what nests under a slug that stays put. `undefined` while no page is open keeps the resource idle | `createBacklinksKey(page) → Accessor<BacklinksKey \| undefined>` (an application of `createPageKey`), `backlinksKeyOf`, `sameBacklinksKey` (`@outl/shared/namespace`) | `crates/outl-frontend-shared/src/namespace/backlinks-key.ts` |
| Whether a section fed by a reply that lands **after** the first paint is on screen: a first load draws nothing, a refetch keeps its rows, and an empty state is an answer rather than a guess. The half root `CLAUDE.md`'s "shows its own placeholder in its own section" leaves open — a placeholder that then collapses to nothing is the blink, measured at 95px appearing and leaving on every page with no backlinks | `lateSectionVisible({ answered, count, keepWhenEmpty })` (`@outl/shared/outline`) | `crates/outl-frontend-shared/src/outline/late-section.ts` |

---

## The `outl-actions` public surface

Moved to [`outl-actions-surface.md`](outl-actions-surface.md).

It is a module-by-module **reference**, while everything above is keyed
by *intent*; keeping both here put two taxonomies in one document and
took it 54% past the 50k ceiling.
