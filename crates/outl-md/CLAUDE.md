# CLAUDE.md — outl-md

The boundary between **what the user sees** (clean markdown) and **what the core processes** (op log with stable IDs).

If this crate misroutes a block during matching, the user perceives "outl deleted my work" — even if the op log still has it.
Treat matching with the same paranoia as the CRDT.

> The **canonical reuse index** for the whole workspace is the [Shared primitives catalog](../../docs/shared-primitives.md) — index plus three parts ([core](../../docs/primitives-core.md), [markdown](../../docs/primitives-markdown.md), [actions](../../docs/primitives-actions.md)), mirrored in condensed form at [`.github/instructions/shared-primitives.instructions.md`](../../.github/instructions/shared-primitives.instructions.md).
> This crate's rows live mostly in the [markdown pipeline](../../docs/primitives-markdown.md) part.
> The detailed list below describes this crate's responsibilities; the catalog is the "intent → use this" cross-crate index you should grep first when adding any helper.

## What this crate owns

- Parse `.md` (clean, no IDs) → outline AST.
  **A leading `---` YAML frontmatter fence is split off, never read as outline** (issue #281): verbatim in `ParsedPage.frontmatter`, byte-for-byte back out of `render`, and in the op log under `frontmatter::PAGE_FRONTMATTER_KEY` so a tree projection re-emits it.
  Preserved, not interpreted; `parse_fragment` skips the step, and [`docs/markdown-frontmatter.md`](../../docs/markdown-frontmatter.md) owns the rules.
  Parser is **permissive at every depth, not just depth 0**:
  lines that don't match the outl dialect (e.g. a leading `# heading`, a stray paragraph, an HTML snippet) are preserved verbatim as a recovered block.
  A sibling when found at depth 0, a child of the block above it when found indented with no open continuation to absorb it.
  Every recovery is recorded in `ParsedPage.warnings: Vec<ParseWarning>` (kind `UnrecognizedBlockMarker`).
  Nothing is silently dropped, at any depth; surfaces show the warning list so the user can clean the file at their pace.
  Multi-line bodies (including `> ` blockquote continuation lines, `TODO ` / `DOING ` / `DONE ` continuations, and free-text continuations) land verbatim in `OutlineNode.text` separated by `\n`;
  the prefix on each continuation line is preserved by the same "trim leading indent, append to text" path so blockquote bodies round-trip cleanly as CommonMark.
  **What the parser preserves (blank lines, own indentation, a leading newline, both fence characters, a BOM), and the four shapes that are known-unfixed on purpose: [`docs/markdown-format.md`](../../docs/markdown-format.md#what-the-parser-preserves-and-what-it-still-gets-wrong).**
  Getting any of them wrong is the issue #210 producer, measured at 41 pages / 387 lines on a real workspace and 0 after the fix.

- **The URL-over-selection rule** (`link_paste.rs`): `pasteable_url` and `link_over_selection`, re-exported at the crate root.
  String in, string out: the answer replaces only the selected range, so no offset crosses the contract and each client splices in its own units.
  The webviews keep a TypeScript mirror (`@outl/shared/paste/link`) because `preventDefault()` must be decided inside the `paste` event.
  `tests/link-paste-cases.json` pins both sides, and a new case goes there, never to one suite alone.
  A selection holding `[`, `]`, `#` or `((` gets no link because `try_md_link` makes the label opaque text, and a tag or block ref inside it would drop out of backlinks.
  [`docs/paste.md`](../../docs/paste.md#paste-a-url-over-selected-text) owns the user-facing rule.

- Render outline AST → `.md` (clean, no IDs).
  Each line in `OutlineNode.text` after the first is emitted at `indent + 1`; the renderer **does not invent** prefixes on continuation lines — whatever the user (or the parser) put in `text` round-trips as-is.
  Block-kind markers (`TODO `, `DOING `, `DONE `, `> `) are owned by `outl-actions` (`todo.rs`, `quote.rs`); this crate only preserves them verbatim, which is why `DOING ` needed no parser change.
  The lone exception is `outline_ops::count_todos` (the progress chip's `(done, total)`): `DOING` counts toward the total, never toward `done`.
  It reads both spellings and unwraps one `"> "` first, so it counts what the TUI draws; `split_todo` does not (see `outl-actions/CLAUDE.md`).
- Read/write `.outl` sidecar (JSON, sibling file) — current version `2`, reads v1 transparently (handles backfilled on load; missing `text` stays empty and level 2 skips that block).
  **Additive fields ride at the same version — see [Sidecar versioning](#sidecar-versioning-both-directions) before touching `SIDECAR_VERSION`.**
  The sidecar is **structural metadata only** (id, line, indent, content hash, ref handle, last-synced text).
  State that must converge between devices (fold flags, pinned, etc.) goes through the op log in `outl-core`, never here.
- The 3-level matching algorithm (external edit → reconstruct IDs).
  `matching.rs` owns the level walk; `similarity.rs` (crate-private) owns level-2 scoring and the global-confidence assignment that decides which new block keeps which old id.
- Diff (old AST + new AST + old sidecar blocks) → minimal sequence of `Op`s, preserving `ref_handle` verbatim on level-1/2 matches.
  The old-handle lookup is O(N) overall (HashMap by id), not O(N²) — never reintroduce a linear scan per new block.
  **`diff_to_ops` only emits structural ops (Create / Move / SetProp); a second pass inside `reconcile_md::sync_block_text` walks the AST + new sidecar in lockstep and emits one `Op::Edit` per block whose text differs from the workspace.
  Skipping that pass silently zeroes text across devices — local stays fine, peer replays an empty tree, iCloud ships the empty `.md` back.**
  **Page-root id derivation.**
  When a `.md` has **no sidecar**, `reconcile_md` seeds the page/journal-root id with `NodeId::from_slug(file_stem)`, **never** a fresh `NodeId::new()`.
  A page root's identity is its slug.
  Minting a time-based ULID here split a day's journal across two competing roots.
  That happened when the same `journals/YYYY-MM-DD.md` was reconciled on a device that had no `.outl` yet (external editor, peer that shipped only the `.md`, crash before the sidecar landed).
  `ensure_page_root_in_tree` then writes that same slug into `page-slug`, so the id and the property stay in agreement.
  **It also revives a page root out of the trash**, and is one of two places that do: the `Move` fires for any parent that is not `root()`, and `TRASH_ROOT` is one.
  The other is `outl_actions::page::revive` (issue #473), which **trashes the page's children first** where this path leaves them live.
  Not drift: this path holds a file whose content is evidence of intent the op log does not have, so it answers "make the tree match this", while the open path answers "the user wants to write here today".
  **Do not route this through `revive_if_trashed`.**
  It would trash blocks whose text is in the `.md` being reconciled, and the parse right after would recreate them with fresh ids, breaking every `((blk-…))` handle aimed at them.
  Pinned by `outl-actions/tests/revive_convergence.rs`.
- **`remind`** — the `remind::` block-property grammar (`3pm every 1h until DONE`) ↔ `RemindRule`, both directions: `parse_remind` reads one, **`format_remind` writes one back out**.
  The inverse is what keeps an authoring picker (mobile's "Remind me…" sheet) from becoming a second owner of the grammar in TypeScript — the pairing rule under [Reuse-first](#reuse-first), applied.
  It emits 24-hour times, leaves `until DONE` implicit, and round-trips everything `parse_remind` produces.
  A hand-built `RemindRule` outside that domain has no spelling in the grammar (an `every_minutes` neither under 1000 minutes nor a whole number of hours or days), and re-parses as an invalid interval rather than as a different schedule.
  **Syntax only.** *When* a rule actually fires is `outl_actions::reminders` — one owner for the schedule math, wrapped by every client and OS bridge.
  Permissive like the rest of the parser: an unreadable rule yields `rule: None` plus `ParseWarningKind::Remind*` records, and the property stays on disk verbatim so the user can fix the typo in place.
  `parse` validates a `remind::` property line as it reads it, so the warnings carry the exact source line.
  User-facing spec: [`docs/reminders.md`](../../docs/reminders.md).
- **`outline_ops`** — pure `Vec<OutlineNode>` AST helpers (`flat_count`, `path_for_index`, `insert_sibling_after/before`, `indent_at_path`, `outdent_at_path`, `delete_at_path`, `move_up_at_path`, `move_down_at_path`, …).
  `rotate_siblings` / `can_rotate` (with `Direction` and `Rotated`) are the one move: a run of siblings steps past its neighbour, dragging every subtree, and `Rotated` reports the flat sizes so a caller can rotate its own parallel list the same way.
  `move_up_at_path` / `move_down_at_path` wrap it with a single-block run; the TUI's Visual range move and Insert move call it directly.
  `insert_sibling_after_with_text` is the same insert as `insert_sibling_after` but seeds the new block's text — the TUI's in-flight block-split on Enter mid-text (issue #184).
  They operate on an in-flight AST that hasn't been parsed back into a workspace yet, so they sit in `outl-md` (UI-agnostic, no `Workspace`) rather than in `outl-actions`.
  The TUI re-exports them through a one-line shim at `outl-tui/src/outline_ops.rs`; the mobile client consumes them directly.
  **Insert helpers clamp**:
  `insert_sibling_after/before` clamp the computed position to `siblings.len()` instead of panicking when a caller passes a path the live tree no longer satisfies,
  (typical case: page parsed to zero blocks because its content didn't start with a `- ` marker, but the TUI's `selected` cursor defaulted to `[0]`).
  Falling back to "append at the end" is the right shape — the user's intent ("create a new block") is satisfied, no data is lost.
  **`siblings_mut` returns `Option<&mut Vec<OutlineNode>>`.**
  A stale *nested* path (e.g. `[13, 0]` left over after an outline shrank) can walk past a parent level that no longer has that many children — the leaf-only clamp above only covered a path of length 1 against an empty page.
  Callers treat `None` as "the path no longer resolves": the structural ops no-op, the insert helpers fall back to appending at the top level.
- **Emoji catalog** (`emoji.rs`) — GitHub gemoji catalog (backed by the [`emojis`] crate).
  `shortcode_to_unicode("tada") → Some("🎉")` is the one-way resolver every renderer uses;
  `search(query, limit) → Vec<EmojiHit>` powers the `:shortcode:` autocomplete shared by TUI / mobile / desktop through the `outl_emoji_search` Tauri command,
  and **iterates every alias** (`emoji.shortcodes()`, not `shortcode()`) so the autocomplete returns the same set the parser accepts (`:+1:` and `:thumbsup:` both surface).
  `is_valid_shortcode_char(c)` is the char-level alphabet check — exported so consumers walking buffers char-by-char (`try_emoji`, TUI's `detect_trigger`) avoid allocating a 1-char `String` per keystroke.
  The parser only tokenizes `:foo:` when `shortcode_to_unicode` finds `foo`, so unknown input (`:notarealemoji:`, `meeting at 14:00`) stays plain.
  **Never retro-translate `glyph → shortcode`** — multiple shortcodes can alias the same codepoint (`:+1:` and `:thumbsup:` both → 👍) so the disk form would become lossy.
- **Inline tokenization** (`inline.rs` + its sibling slices) — `**bold**`, `~~strike~~`, `==highlight==`, `[[refs]]`, `#tags`, `((blk-XXXXXX))`, `!((blk-XXXXXX))`, `![[page]]`, `![alt](url)`, `:shortcode:`.
  `inline.rs` owns the scan (`tokenize` / `tokenize_owned`), the `match_one` precedence table, and `inline_to_source` (the inverse that re-emits the source).
  One matcher family per sibling module: `emphasis.rs` (delimiter pairs), `reference.rs` (`[[name]]`, `((blk-…))`, `!((blk-…))`, `![[page]]`, `#tag`, `is_valid_block_handle`), `link.rs` (`[text](url)`, `![alt](url)`), `shortcode.rs` (`:emoji:`).
  The token vocabulary lives in `token.rs` and prose flattening (`plain_text`) in `plain.rs`.
  All of them are private modules re-exported through `inline`, so every `outl_md::inline::…` path stays stable.
  `==highlight==` (Roam's `^^highlight^^` on import) rejects a space adjacent to either marker so a spaced `==` operator stays plain — unlike `~~strike~~`.
  `![alt](url)` (`InlineTok::Image` / owned `InlineToken::Image { alt, href }`) is the image / embedded-asset token.
  `try_image` runs right after `try_embed` in `match_one` so the leading `!` is never stranded before `try_md_link` claims the bare `[`.
  Alt may be empty (`![](url)`); the url must be non-empty; `![[…]]` does not match it.
  Clients decide `<img>` vs file chip by inspecting the url extension (`wikilink::is_image_target`).
  `![[page]]` (`InlineTok::PageEmbed` / owned `InlineToken::PageEmbed { value }`, serde `"pageembed"`) is the **page embed** — the page-level twin of `!((blk-…))`, issue #190.
  `try_page_embed` sits ahead of both other `!` openers in `match_one`, being the most specific of the three, and ahead of `try_md_link` for the same reason `try_image` is: otherwise the `!` is stranded and the `[[name]]` behind it reads as a plain ref, silently demoting every embed to a link.
  It is a page **reference**, not an inert token — it produces a backlink (`outl_actions::mentions`) and a rename respells it (`outl_actions::link_rewrite`), so the two deliberately-exhaustive `match`es there both name it.
  **An image target is refused**: `![[photo.png]]` stays `Plain("!")` + `PageRef`, because `wikilink::convert_image_links` already owns that spelling on the way in from a vault, and one spelling with two owners silently resolves to whichever runs second.
  The refusal also means this matcher only ever claims input that previously meant nothing.
- **Cursor introspection** (`cursor.rs`) — "what token sits under the caret?", re-exported through `inline` so `outl_md::inline::{…}` paths still resolve.
  `ref_at_cursor` resolves to a navigable `RefTarget::{Page, Journal, Tag, Block}`;
  `link_at_cursor` resolves a markdown link `[text](url)` under the caret (anchor OR url) and returns its URL — the building block for a client that opens links externally (the TUI's `g x`, issue #183);
  `byte_index_for_char` converts a char index (cursor column) to a byte offset.
  **UI-agnostic.**
  TUI, future Tauri GUI, and mobile clients all consume the same `InlineTok` / `RefTarget` types and map them to their own primitives (`Span`, HTML, `AttributedString`, `AnnotatedString`).
  Two forms:
  - `InlineTok<'a>` + `tokenize` — borrowed, zero-copy.
    Use inside Rust where the source string outlives the tokens.
  - `InlineToken` (owned) + `tokenize_owned` — Serde-friendly, suitable for wire payloads.
    `outl-actions` attaches the result to `OutlineNode.tokens` so mobile renders without a TS tokenizer.
    Adding a variant to `InlineTok` requires adding the matching variant to `InlineToken` plus the conversion in `InlineToken::from_borrowed` in the same change.
  **Underscore emphasis rule (CommonMark):** `_` does not open or close emphasis when it appears inside a word (no surrounding whitespace/punctuation on both sides).
  `chamados_chat`, `inc_lag1`, `prod.ml_atendimento` stay literal.
  `*` is not subject to this restriction — it works mid-word.
  Enforced in `try_italic_under` / `try_bold_under` via the `closing_underscore` helper.
  `inline.rs` was split by responsibility to stay under the file-size guard, so new code has one obvious home.
  A token variant goes in `token.rs` (both forms, same change); a new matcher goes in the sibling module for its family, plus its slot in `match_one`; a caret-resolution helper goes in `cursor.rs`.
- **Frontmatter** (`frontmatter.rs`) — the `---` fence, for two consumers with opposite jobs: the dialect parser **preserves** it (see Parse above), the importers **translate** it into `key:: value`.
  One scan behind `split_frontmatter` / `split_frontmatter_counted` / `frontmatter_line_count`, so "where does the fence end" has one owner; `render_frontmatter` is its inverse.
  **`strip_bom` lives here too, not in `parse`.**
  The scan and the grammar have to agree on where the file's first real byte is, and while only the grammar stripped, `\u{feff}---` was frontmatter to `parse` and no fence at all to `frontmatter_line_count` — so `unlogged` skipped none of the fence's lines, reported them as content the log never saw, and froze every `.md` a Windows editor wrote.
  Permanently: the write that drops the BOM is the same write being refused.
  Two copies of "where the BOM ends" is the same class of divergence as two copies of "where the fence ends".
  `parse_frontmatter(yaml, drop_keys) → Frontmatter { title, props, dropped }` is the importers' half: `title` lifted, `tags` → `#name`, drop-list applied, values verbatim.
  Date normalization stays with the caller (the flexible date parser lives in `outl-actions`, which depends on this crate), as does source-specific key policy.
  `extract_leading_h1` lifts a leading `# H1` line into a title (first non-blank line only).
- **External wiki-link rewriting** (`wikilink.rs`) — `rewrite_wikilinks` / `clean_wikilink_target` collapse `[[Note|alias]]` / `[[Note#heading]]` / `[[Note^block-id]]` / `[[folder/Note]]` to canonical `[[Note]]`;
  `convert_image_links` / `is_image_target` turn image wiki-links and embeds (`![[img.png]]`, `[[a/b.jpeg|cap]]`) into standard CommonMark links with the folder path preserved.
  Pure text → text; no vault layout or routing policy.
- **Tables** (`table.rs`) — the pipe-delimited table, which is **not a new block kind**: a block whose text carries the rows, like a fence or a `> ` quote, so the op log never learns a new shape.
  `table_span` answers "do the lines starting here form a table" (what lets `parse` claim pasted rows as **one** block instead of one recovered block per row, with no warning); `parse_table` decomposes a block's whole text into cells + `ColumnAlign`; `tokenize_table` is the same reading with every cell through `tokenize_owned`, shipped to clients as `BlockNode.table` so none of them splits pipes for itself (a client that did would have no tokenizer and would render a cell's `[[ref]]` as literal text).
  `render_table` writes the canonical column-padded form, `tsv_to_markdown` / `from_delimited` read a spreadsheet's clipboard, and `unescape_cell` is the single owner of "what does a cell *show*" (`\|` → `|`), asked by both the TUI's grid and `tokenize_table`.
  **The parser does not reformat.**
  Re-emitting a hand-written table through `render_table` on read is a whitespace-only rewrite that the reconcile turns into an `Op::Edit` per table — churn for a space nobody typed.
  Alignment is a render decision; `render_table` is for where outl *creates* a table (a tabular paste, the TUI painting a grid).
  **Nothing is dropped**: GFM truncates a row wider than its header, `Table::columns` widens instead, and a short row pads.
  **A table is recognised by shape, not by a marker**, which makes it the one construct that can swallow a line meant for something else — so `is_row` refuses every line another part of the grammar already owns (a bullet, a `key:: value` property, a fence opener), and `table_span` asks it of the **delimiter row too**, not only the header and body.
  `is_delimiter_row` answers a narrower question (is every cell a rule) and `- | -` satisfies it, so the two are not interchangeable: reading a table around that bullet renders it back at `indent + 1`, where the next parse makes it a *child* — and `content_lines_missing_from` then reports a line the log does hold, which withholds `last_synced_hash` and freezes a page with nothing wrong with it (invariant 8).
  Pinned by `a_bullet_shaped_delimiter_row_is_not_a_delimiter_row` / `a_property_line_is_not_a_body_row` / `a_fence_opener_is_not_a_body_row` (`table/tests.rs`), the `table_bullet_rule.md` and `table_then_property.md` corpus files, and `arb_table_block` in `tests/block_text_roundtrip_properties.rs` — **the generator is the part that matters**: all three shapes were found by probing, none by a hand-written case.
  User-facing spec: [`docs/markdown-format.md` → Tables](../../docs/markdown-format.md#tables).
- **Tag predicates** (`tag.rs`) — boundary-correct "does this text mention `#tag`?", built on the tokenizer.
  `#tag-longer` / `#tagged` never match `tag`; a `#tag` inside a `` `code` `` span is not a tag.
  Consumers must use these instead of `text.contains("#tag")` (the substring form is the false-positive bug this module deleted from the CLI, and then from the ` ```query ` DSL).
  Two of them, because two callers ask different questions: `text_contains_tag` is exact and case-sensitive (`#tag/sub` is a *different* tag), used by backlinks and tag counting; `text_contains_tag_or_child` is case-insensitive and answers for namespace children (`#ops/deploy` matches `ops`, `#opsec` does not), used by the query DSL's `tag:` / `not-tag:`.
  The boundary is what lets a **negative** filter be trusted — `not-tag: work` must not swallow `#workflow`.
- **Search** (`search.rs`) — the single owner of "does this text match what the user typed, and how well".
  `SearchQuery` folds once and splits on whitespace; every term is required, in any order, and `Tier` ranks exact > prefix > contains > scattered.
  Callers pass already-folded haystacks (`text_fold`, `fold`), and a miss costs one scan because the terms are checked before the phrase.
  `rank_pages` ranks anything `PageNamed` by title, slug and aliases.
  TS mirror `@outl/shared/search`, pinned by `tests/fixtures/search_cases.json`.
  Never a second matcher in a client or another crate.
- **In-page find** (`find.rs`) — `find_in_text` / `find_in_outline`: literal matches as **char** ranges, always case-insensitive, `flat_index` = `outline_ops::index_for_path`'s preorder.
  **Case folds per char (`char_eq_ci`), never over a lowercased copy**, since `'İ'.to_lowercase()` is two chars and shifts every offset after it.
  Why it is not `search_block_text`: [catalog §6](../../docs/primitives-markdown.md#6-indices-and-search-outl-mdindex--block_index).
- **Block index** (`block_index/`) — `NodeId → BlockEntry`, `ref_handle → NodeId`, `NodeId → [BlockReference]` (reverse refs), `(slug, dfs_path) → NodeId` for location lookup.
  Population is two-pass (`collect_page_blocks` then `collect_page_refs`) so reverse edges survive arbitrary page-load order during the initial build.
  Lookups are O(1).
  **Two population paths, one shape.**
  From **disk** (`collect_page*`) — a parsed AST plus the sidecar that supplies the ids.
  From the **tree** (`collect_page_blocks_from_tree` per page, then `collect_refs_from_indexed` once) — an `IdentifiedNode` forest projected from the op log, which already carries its ids; built by `outl_actions::index::derive`.
  The tree-side pass 2 reads the blocks **already in the index** rather than a caller's forest, so the caller need not hold one alive across both passes; it is idempotent (rebuilds the reverse map) and must run only after every page's blocks are in.
  The tree path cannot hit the disk path's **positional skip**: `walk_blocks` pairs the AST with `sidecar_blocks[cursor]` and drops any block whose `content_hash` disagrees, so one block typed before reconcile ran desynchronises the cursor and silently removes the rest of the page from the index (search stops finding it, its `((blk-…))` stops resolving).
  Everything else — handle assignment, collision expansion, DFS numbering, reverse-ref collection — runs through the same helpers, so a fix to one is a fix to both.
  `IdentifiedNode` is the tree-side input type: `OutlineNode` deliberately carries no id (invariant 2 — ids live in the sidecar), and a tree projection has the opposite problem, so the two shapes cannot be one type.
- **Workspace index** (`index.rs`) — page-level (`slug → PageEntry`) plus block-level (re-exports the `BlockIndex` API).
  **Does not carry backlinks.**
  Backlinks live in `outl_actions::backlinks` / `outl_actions::backlinks_index` so every client computes them straight from the `Workspace` — an earlier parallel cache on this index hid self-references on one surface while the other showed them.
  Public surface includes `resolve_block_ref(handle)`, `block_by_id`, `block_at_location(slug, &[usize])`, `block_refs_to(id)`, `iter_blocks`, `block_count`, `search_block_text(query, limit)`, `search_pages(query, limit)` (title, slug and aliases through `search::rank_pages`).
  `block_index()` borrows the inner `BlockIndex` so a consumer that already holds a `WorkspaceIndex` can reuse its primitives through one value.
  `block_at_location` is the O(1) replacement for scanning `iter_blocks()` to find the entry for a known `(page, dfs_path)`, e.g. when the TUI translates a keyboard chord onto a specific block.
  `PageEntry` carries the page-level metadata every UI surface reads (`slug`, `title`, `icon`, `is_journal`, `pinned`, **`page_type`**);
  `pages_by_type(t)` filters pages by their `type::` property (case-insensitive), powering the `@` mention autocomplete that lists `type:: person` pages.
  `patch_pages(pages)` is the batch form of `patch_page` (two passes, so a block cited by a page earlier in the batch than its target still gets its edge); `patch_page` delegates to it.
- **Disk index cache** (`index_cache.rs`) — `DiskIndexCache` holds a `WorkspaceIndex` plus a fingerprint (len, mtime, inode of the `.md` and its sidecar) per page.
  `refresh()` lists the page files and re-reads only the pages whose fingerprint moved, appeared or left; a slug is re-read whole, across every file that holds it (a slug can live in both `pages/` and `journals/`).
  It revalidates instead of being invalidated, so no writer has to know it exists; `last_refresh()` returns a `RefreshStats` saying reused versus rebuilt.
  It does **not** promise reverse refs held by unchanged pages to a block that only now exists, nor the detection of a rewrite with identical len + mtime + inode.
  A file whose read fails for a reason that may pass (an I/O error on the `.md`, or on a sidecar that exists) is **not** recorded, so the next refresh reads it again; recording it kept the page out of the index for as long as its stamp held still. `patch_pages` returns those sidecar paths for that reason. A non-UTF-8 `.md` or a corrupt sidecar is recorded, since a re-read gives the same answer.
  The host-side owner of the slot is `outl_tauri_shared::disk_index`.
- **Slugify** (`slug.rs`) — `[[Avelino]]` → `pages/avelino.md`.
  The user-facing name is preserved verbatim in the page's `title::` property.
  Full rule: [`docs/concepts.md` → Slugs](../../docs/concepts.md#slugs).
  **A letter or digit outside the fold table keeps its own spelling**, so `[[你好]]` is `pages/你好.md` — dropping them put every CJK, Cyrillic, Greek and Hangul name on one slug, and the page id derives from the slug ([issue #405](https://github.com/outlmd/outl/issues/405)).
  Two consequences to keep in mind when touching this:
  **the input is NFC-normalised**, because the slug decides the `NodeId` and one name spelled two ways would be two pages — `reconcile::page_root::slug_from_md_path` normalises the read-back direction for the same reason;
  and **the output is capped below `MAX_SLUG_BYTES`**, leaving room for the `.<slug>.outl.tmp` the atomic write needs, with a digest of the whole slug appended so two long names stay two pages.
  **The `/` fold is load-bearing, not a limitation.**
  `[[os/linux]]` becomes `pages/os-linux.md` because a slug is a single path component (`outl_actions::page::is_valid_slug` rejects `/`), and the `/` survives in `title::`.
  That is exactly where page namespaces are read from (`outl_actions::namespace`, issue #275).
  So **do not teach this function to preserve `/`** to "support nested tags": the hierarchy already works, and the change would cost a directory layout, a sidecar path change and a migration for nothing.
  `reference.rs`'s `try_tag` already accepts `/` inside a tag name at any depth, which is the other half of the same design.
- **`derive_ref_handle(NodeId) -> String`** (`sidecar/digest.rs`) — deterministic: `blk-` + last 6 chars of the ULID's Crockford base32, lowercased.
  Same input always yields the same handle so two devices agree on what `((blk-XXXXXX))` means.
  On a collision inside a single workspace, the **second** block to land gets its handle lazily expanded one character at a time (drawing from the same ULID tail) until unique — both the winner and the loser stay independently resolvable.
  The sidecar still records the deterministic 6-char form; the expanded handle lives in `BlockEntry.ref_handle` in memory and in the workspace handle map.
- **`BlockEntry.text_fold: String`** — lowercased cache of the block's `text`, populated at index build.
  Powers the multi-term `search_block_text` (through `BlockIndex::search_text`) and the query DSL `text:` without allocating per keystroke.
  Public field, but consumers must not build `BlockEntry` by hand — go through the index population path so `text_fold` stays consistent with `text`.
- **Asset links** (`asset.rs`) — the pure text/hash primitives behind `[name](assets/<hash>.<ext>)`.
  `ASSETS_DIR` (`"assets"`), `hash_bytes(bytes) -> String` (hex SHA-256, used as the on-disk filename stem so identical uploads dedupe to one file), `asset_rel_path(hash, ext) -> String`.
  `is_asset_link(url) -> bool` distinguishes a workspace-relative `assets/…` / `./assets/…` / `/assets/…` link from an external scheme.
  Re-exported at the crate root as `outl_md::{asset_rel_path, hash_bytes, is_asset_link, ASSETS_DIR}`.
  This module never touches the filesystem — the copy-into-workspace step lives in `outl_actions::asset` (`import_asset`, `resolve_asset_path`), and cross-device transfer lives in `outl-sync-iroh`.

- **Crash-safe file I/O** (`atomic.rs`) — `write_atomic` (tmp + fsync + rename, then fsync of the parent directory so the rename itself survives a power loss) and its read counterpart **`read_for_rewrite`**.
  `read_for_rewrite` treats a missing file as empty (a page that doesn't exist yet is legitimately an empty AST) and **propagates every other I/O error**.
  Any read-parse-mutate-render-write path must use it.
  `fs::read_to_string(p).unwrap_or_default()` turns a transient `EIO` — or an iCloud placeholder whose bytes haven't been downloaded — into an empty AST that is then rendered over the real page.
  The sidecar is rebuilt to match, so the hashes agree and no later scan can detect the loss.
  That was a P0 (`outl-actions::journal::apply::mutate_page_md`, `outl-actions::outline`, the TUI's page load).

## What this crate does NOT own

- The op log → `outl-core`
- File watching / debounce → `outl-cli`
- Reconcile TUI → `outl-tui`
- Network sync → `outl-sync-iroh` (P2P via iroh, default transport; file/iCloud opt-in)

## The 3-level matching algorithm

The three levels, the tiebreakers, the edge cases and the guard that refuses an oversized orphan list:
[`docs/markdown-format.md`](../../docs/markdown-format.md#3-level-matching) → "3-level matching".

**Read it before touching `src/matching/`.** Invariant 8 in the root `CLAUDE.md` exists because a earlier version of this algorithm deleted content the op log had never seen.

## Sidecar format

Current version: `2`.
Full spec in [`docs/markdown-format.md`](../../docs/markdown-format.md#the-outl-sidecar).

```json
{
  "version": 2,
  "page_id": "01HXY8KJZQ9T8M7VN3P2R6S4A0",
  "last_synced_hash": "sha256:...",
  "last_synced_at": "2026-05-24T11:22:00-03:00",
  "blocks": [
    {
      "id": "01HXY8KJZQ9T8M7VN3P2R6S4A1",
      "line": 1,
      "indent": 0,
      "content_hash": "sha256:...",
      "ref_handle": "blk-r6s4a1",
      "text": "decide the storage backend"
    }
  ]
}
```

Build entries through **`SidecarBlock::from_text(id, line, indent, text)`** so hash, handle, and stored text always describe the same revision.
Only a caller preserving a previous (expanded) handle should build the literal and override `ref_handle`.

- `content_hash` = SHA-256 of the **block's textual content** (not children).
- `ref_handle` = short user-typeable handle for `((blk-XXXXXX))`. v1 sidecars (no field) load fine — the handle is backfilled in memory via `derive_ref_handle`.
  The next write persists the current version.
  On collision, expansion may produce a 7+ char form (see `derive_ref_handle` above).
- `text` = the block's content **as of the last sync**, verbatim and untruncated — the "before" side of level-2 matching.
  Optional and additive: a payload without the field loads fine with an empty string and level 2 skips those blocks.
  There is nothing to backfill it from, since the whole value of the field is holding the text as it was *before* the `.md` changed.
  **Trade-off, decided deliberately:** this duplicates the `.md` body inside the sidecar.
  A truncated prefix (or prefix + length) would be smaller, but it makes two blocks sharing a long opening look identical.
  A level-2 false positive then hands one block's id *and its `ref_handle`* to a different block — the exact corruption matching exists to prevent.
  The sidecar is a rebuildable cache sitting next to the file it describes, so the cost is disk, and the alternative's cost is user trust.

### Sidecar versioning (both directions)

`version` answers one question for a reader that did not write the file: *can I still trust the fields I know?*
Canonical spec: [`docs/markdown-format.md` → Sidecar versioning](../../docs/markdown-format.md#sidecar-versioning).
The short version, because getting it wrong is a P0:

- **Backward** (new binary, old payload) — always supported down to `MIN_READABLE_SIDECAR_VERSION`.
  Never drop a read path.
- **Forward** (already-shipped binary, new payload) — every released binary rejects `version > its own SIDECAR_VERSION`, and you cannot patch the copies already on users' machines.
  An unreadable sidecar used to look exactly like a missing one downstream: no old blocks → every block at level 3 → fresh ULID each while the old ids stayed in the tree.
  One boot of a stale device on a shared iCloud folder duplicated the page and rotated every `((blk-…))` handle, and the newer binary did the same in reverse next boot.
  TestFlight lag and closed laptops mean the fleet is *always* mixed.

Therefore:

1. **Adding an optional field does NOT bump `SIDECAR_VERSION`.**
   `#[serde(default)]`, and detect the feature by **field presence, never by version number**.
   `pipeline_version` and `text` are both additive and both live at version `2`.
2. **Bump only when an older reader would _misread_ the file** — an existing field changes meaning, changes encoding, or disappears.
   Then `UnsupportedVersion` on the old side is the *desired* outcome.
3. A bump is a coordinated release with a migration note and an `outl doctor` path, not a patch.

`reconcile_md` **propagates** `UnsupportedVersion` rather than treating the page as sidecar-less — a newer peer's file is not corruption, and rebuilding over it is what turns a version mismatch into duplicated blocks.
Unparseable JSON still rebuilds (never block on a corrupt sidecar).
Pinned by `tests/mixed_version_sidecar.rs`, which models the shipped v2 binary explicitly and runs it against the current one over the same files.

**The withheld `last_synced_hash` (invariant 8) is not free on old peers, and no value is.**
An empty hash makes a shipped binary re-read the page with its own parser; a real one authorises it to render the tree straight over the `.md`.
Its two gates are complementary, so nothing disarms both, and moving the signal into `version` arms the duplication loop above.
Measured numbers, the refuted "the guard never re-arms" claim, and four regression tests live in the `tests/mixed_version_sidecar.rs` module doc.
Open in [issue #210](https://github.com/outlmd/outl/issues/210).

**Sidecar is not a sync surface.**
UI state that must converge between devices — fold flags, pinned, selection, anything user-meaningful — goes through the op log (`outl-core`), not here.
iCloud / Syncthing sync the sidecar file as one blob with last-write-wins semantics, so two devices flipping different fields in the same window lose data.
The op log gives each actor its own jsonl, lets the FS sync per-file without conflict, and reconverges through the CRDT.
See the root `CLAUDE.md` invariant 7.
- Sidecar lives next to the `.md` as `pages/<slug>.outl` (no leading dot).
  Replicated between devices alongside the `.md`.
  Don't gitignore by default.
  The dotfile form (`.foo.outl`) was abandoned because iCloud Documents skips dotted paths during cross-device sync.
- **Stale entries are skipped during index build.**
  When a sidecar block's `content_hash` no longer matches the corresponding block in the `.md`, that entry is left out of the workspace index instead of polluting it with a wrong subtree.
  The block reappears in the index after the next reconcile updates the sidecar.

## Outl markdown dialect

> **What it costs to add a token to this dialect:** [RFC 0008](../../docs/rfcs/0008-markdown-dialect-and-sidecar-tokens.md).

```markdown
title:: example
status:: active
tags:: #project

- top level block
  priority:: high
  - child block with [[page reference]]
  - child block with ((blk-r6s4a1))
  - expanded inline: !((blk-r6s4a1))
  - the whole of another page: ![[projects]]
- another top level
```

- `key:: value` lines at top of file = page properties (frontmatter outliner-style).
- `key:: value` lines nested as children of a block = block properties.
- An empty or whitespace-only property value is emitted as a bare `key::`, which the parser reads back as `""`. Removing a key is `SetProp` with no value, not an empty string.
- `[[name]]` = page reference (bidirectional link).
- `[[2026-05-24]]` = journal reference (renders as date).
- `#tag` = tag (page reference with classification semantics).
- `((blk-XXXXXX))` = inline block reference (renders as the source block's text).
- `!((blk-XXXXXX))` = block embed (renders source block expanded with subtree).
- `![[page]]` = page embed (renders the whole target page's outline expanded).
- `{{query: ...}}` = inline query token (legacy; parsed as opaque text; the ` ```query ` code block is the supported path — see `docs/query.md`).

**No `id::`, no UUID, no HTML comments** — IDs go in the sidecar only.

## Files

```
src/
├── lib.rs
├── parse.rs        # md → AST (no IDs): the grammar, the block-list reader, the frontmatter split
├── parse/
│   └── tests.rs    # the grammar's unit tests (split out to keep parse.rs under the guard, never a seam inside the parser)
├── ast.rs          # OutlineNode, ParsedPage, ParseWarning(Kind) — re-exported by parse
├── property.rs     # `key:: value` line + the page-property header run (private mod)
├── fence.rs        # fenced code: literal capture while the outline grammar is suspended
├── render.rs       # AST → md (clean)
├── outline_ops.rs  # pure Vec<OutlineNode> AST helpers (insert/indent/outdent/delete/move); siblings_mut() is Option-returning, see "outline_ops" above
├── outline_ops/
│   └── tests.rs    # unit tests, incl. the stale-nested-path regression net (split out like parse/tests.rs)
├── sidecar.rs      # read/write .outl JSON; sidecar/{payload,paths,digest}.rs
├── matching.rs     # 3-level matching algorithm
├── matching/
│   └── guard.rs    # match_blocks_guarded — volume guard over level-3 orphans (OrphanGuard, OrphanVolume)
├── similarity.rs   # level-2 scoring + global-confidence assignment (private to the crate)
├── unlogged.rs     # content_lines_missing_from, sidecar_can_answer, sidecar_can_vouch_for, frontmatter_lines_missing_from — "does the op log know this"
├── diff.rs         # AST diff → Op sequence (takes old_blocks to preserve ref_handle)
├── inline.rs       # the scan: tokenize / tokenize_owned, match_one precedence, inline_to_source
├── token.rs        # InlineTok (Plain/Bold/.../BlockRef/Embed/Emoji), owned InlineToken, RefTarget
├── emphasis.rs     # `**`/`__`/`*`/`_`/`~~`/`==`/backtick matchers + the intra-word `_` rule
├── reference.rs    # [[name]], ((blk-…)), !((blk-…)), #tag matchers + is_valid_block_handle + the two writers (block_ref_token / block_embed_token)
├── link.rs         # [text](url) / ![alt](url) matchers (try_md_link reused by cursor)
├── link_paste.rs   # pasteable_url + link_over_selection: a URL pasted over selected text becomes [text](url); BLOCKED_LINK_SCHEMES
├── shortcode.rs    # :emoji: matcher — shape gate + emoji-catalog gate
├── plain.rs        # plain_text — flatten tokens to the prose a human reads
├── cursor.rs       # ref_at_cursor, link_at_cursor, byte_index_for_char (re-exported via inline)
├── emoji.rs        # shortcode_to_unicode, search, is_valid_shortcode, EmojiHit
├── view_state.rs   # the five hidden synced-view keys (`outl-backlinks-filter`, `outl-backlinks-order`, three `outl-section-fold-*`), `is_view_state_key`, `skipped_on_md_read`: `.md` -> tree never emits a `SetProp` for them (RFC 0683)
├── frontmatter.rs  # the `---` fence: split/render/count + strip_bom + PAGE_FRONTMATTER_KEY; parse_frontmatter for importers
├── frontmatter/
│   └── tests.rs    # the fence's unit tests (split out like parse/tests.rs; the scan stays one piece)
├── wikilink.rs     # rewrite_wikilinks, clean_wikilink_target, convert_image_links, is_image_target
├── lang.rs         # canonical(fence) — alias table shared by outl-exec + frontend syntax highlighter
├── index.rs        # WorkspaceIndex — page-level + block-level facade
├── index_cache.rs  # DiskIndexCache + RefreshStats — a WorkspaceIndex revalidated against per-file fingerprints
├── block_index/    # BlockIndex (id ↔ handle ↔ reverse refs) in mod.rs; stored shapes in types.rs
├── reconcile.rs    # the pass; reconcile/{outcome,page_root,text_sync,orphan_log}.rs
├── slug.rs         # slugify page names
├── tag.rs          # text_contains_tag{,_or_child} — boundary-correct #tag predicates over the tokenizer
├── search.rs       # SearchQuery / Rank / Tier / fold / rank_pages — the one "does this match what was typed" rule
├── find.rs         # find_in_text / find_in_outline / char_eq_ci — literal in-page find, char offsets, always case-insensitive
├── view.rs         # render helpers consumed by UIs
├── asset.rs        # ASSETS_DIR, hash_bytes, asset_rel_path, is_asset_link (pure; no filesystem)
└── atomic.rs       # crash-safe write_atomic + its read counterpart read_for_rewrite

tests/
├── roundtrip.rs              # render(parse(md)) == md (property test)
├── search.rs                 # search.rs unit-level rules plus every case in fixtures/search_cases.json; the TS mirror reads the same JSON
├── link_paste_parity.rs      # every case in link-paste-cases.json, plus a tokenize round trip per replacement; the TS mirror reads the same JSON
├── external_edit.rs          # light external edit preserves IDs
├── edit_and_delete.rs        # end-to-end: one save rewords a block AND adds/removes another (level 2)
├── duplicate_block.rs        # Ctrl+D in vscode → first keeps ID, second gets new
├── identical_blocks_swap.rs  # two identical blocks change parents
├── heavy_edit.rs             # >20% content change → level 2 warning
├── similarity_contention.rs  # two new blocks claim one old entry: confidence decides, not index order
├── mixed_version_sidecar.rs  # shipped v2 binary + current one over one folder: no dup, no handle rotation
├── multiline_block_roundtrip.rs  # render → parse roundtrip for multi-line/blank-line/indented/leading-newline block text (issue #210 producer)
├── block_text_roundtrip_properties.rs  # the corpus gate's three properties, generated (proptest) over block text — incl. `arb_table_block`
└── corpus_gate.rs            # the three properties over tests/corpus/

benches/
└── block_index.rs            # resolve / search_block_text on 100k blocks
```

## Bench harness

`cargo bench -p outl-md --bench block_index` measures the cost the `((blk-XXXXXX))` path adds to the index.
Today's numbers (M-series laptop):

- `resolve(handle)` — ~17 ns at 100k indexed blocks.
  O(1) HashMap hit.
- `search_block_text(query, limit)` — ~11-14 ms single-term and ~24 ms two-term (every block a scattered hit, worst case) at 100k blocks, measured on a loaded laptop (per-term scan over the precomputed `text_fold`, ranked by `outl_md::search`).
  Suitable for the autocomplete popup the TUI uses today; future fzf-style scoring can drop in behind the same signature.

## The corpus gate

`tests/corpus_gate.rs` runs three properties over `tests/corpus/`, and it exists because of a measured fact about this crate:

> Across issue #210 — the original defect and all four regressions introduced while fixing it — **every** one was found by running code over 2,827 real `.md` files, and **none** by the unit suite, which was green (237 tests here) at every one of those moments.

The unit tests pin shapes once someone knows them. The corpus is for the shapes nobody thought of: odd indentation, tabs, Roam leftovers, bullets inside fences, unicode separators pasted from PDFs.

The three properties, in the order they were learned:

1. **No line is lost** across `parse → render`.
2. **`render → parse` is a fixpoint** — not merely lossless.
   A document that changes shape on every save mutates the user's file forever and emits an `Op::Edit` per reconcile, which is worse than the bug it replaced: that one at least converged.
3. **The unlogged-content check does not cry wolf.**
   A page the log fully accounts for must not be reported, because that verdict withholds `last_synced_hash` and refuses re-projection — it freezes a page that has nothing wrong with it.

Property 3 did not exist until the defect it catches had already shipped, inside the same PR that named false positives as the worst failure mode available.

**Maintenance rule, the whole of it: when a `.md` bug is found in the wild, its shape becomes a file in `tests/corpus/`.**
Reduce it to the smallest input that reproduces, and do not clean it up — the ugliness is the point.

Two of those files hold bytes an editor's "strip trailing whitespace" would quietly neuter, which is exactly what they exist to pin:
`leading_newline_block.md` **must** keep the trailing space on its `- ` line (that space is how the renderer says "this text starts with a newline"), and `blank_line_before_fence.md` **must** keep its whitespace-only line.
Normalise either and the file still passes while pinning nothing.

## Invariants

1. **Roundtrip stability.** `render(parse(md))` produces a semantically identical `.md` (same tree, properties, content; whitespace may normalize).
2. **No silent block loss.**
   A block falling to level 3 is always in `orphans.log`.
3. **Sidecar is JSON-valid.**
   Always.
   If you can't write valid JSON, you fail.
4. **Sidecar `version` field always present.**
   Future migrations.
5. **`content_hash`** is `sha256(block.content_text())` consistently.
   Same hash function across read and write.
6. **`ref_handle` is preserved across level-1 and level-2 matches.**
   `diff_to_ops` reads it from the previous sidecar's block list and reuses it verbatim,
   so a `((blk-XXXXXX))` already written in another `.md` keeps resolving even if the handle was once expanded past the default 6-char tail.
7. **`derive_ref_handle` is deterministic** — same `NodeId` in, same handle out.
   Two devices building the sidecar independently must agree on what `((blk-XXXXXX))` means.
8. **`last_synced_hash` may only be advanced over content the same call emitted ops for.**
   Writing that hash is a claim — "the op log holds what is in this file" — and every consumer downstream believes it.
   `reconcile_md` is the one place that both reads a `.md` and rewrites its sidecar, so it is the one place that can make the claim falsely.
   Stamp the hash over a block that produced no op and the page becomes hash-faithful with unlogged content.
   That reads as a merely *stale* projection to `apply_page_md_with_sidecar_if_stale`, and gets deleted on the next page open.
   Measured cost on a real workspace: 233 pages, 1,426 lines ([RFC 0210](../../docs/rfcs/0210-md-content-outside-op-log.md), root `CLAUDE.md` invariant 8).
   If you cannot emit an op for something you read, **do not advance the hash**.
   Leave the page looking dirty so the reconcile runs again: a page that reconciles twice is a nuisance, a page that lies about its own state is a data-loss bug.

   **Enforced, not just followed.**
   `reconcile_md` asks `unlogged::content_lines_missing_from` before writing the sidecar and, when it returns anything, writes an empty `last_synced_hash` instead of the real one so the page is looked at again next pass.
   `ReconcileReport.unlogged_lines` carries the count for callers to surface.
   `unlogged.rs` lives here (not `outl-actions`) so the producer can ask the same question its consumers ask; `outl_actions::content_lines_missing_from` / `sidecar_can_answer` / `sidecar_can_vouch_for` are re-exports.
   **A write caller gates on `sidecar_can_vouch_for`, not `sidecar_can_answer`.**
   The second answers a question about the *sidecar* ("can these blocks say what the log held"); the first answers the one about the *file* ("is anything here at risk").
   They come apart for every page whose blocks are all empty: a pre-0.11 sidecar and a page nobody has written in yet have the same shape, and refusing the second froze it ([issue #332](https://github.com/outlmd/outl/issues/332)).
   Pinned by `tests/multiline_block_roundtrip.rs` (`the_hash_is_still_advanced_for_every_shape_a_real_workspace_holds` and siblings).
   The bulk-delete half has the same shape: `reconcile_md_with_guard` refuses the whole pass (`ReconcileError::BulkDelete`) instead of trashing an oversized orphan list — see **Second hard rule** under [`docs/markdown-format.md` → 3-level matching](../../docs/markdown-format.md#3-level-matching).

   **A block list cannot answer for the frontmatter fence**: it rides `Op::SetProp`, so `content_lines_missing_from` skips the region and `frontmatter_lines_missing_from` asks the render instead, with `last_synced_hash` as the witness that the log held the disk fence (a fence edited on disk since then is a loss, a peer's edit is not).
   Two channels, neither interchangeable; pinned by `tests/frontmatter_roundtrip.rs`.
   The migration off a pre-fence sidecar (YAML lines recorded as blocks) is exempt from the bulk-delete **count** only, via `match_blocks_guarded_except` + `frontmatter::is_legacy_fence_block`, and only when the `.md` still has a fence carrying those lines.
   **The pre-table sidecar is the same shape** (issue #329): one block per table row, consolidated into one table block, so a page that is mostly the table orphans 100% of its known blocks and the guard would refuse the migrating pass forever. `table::TableLines` is its predicate (an occurrence-counted multiset: each line on disk exempts at most one orphan), and like the fence one it is positive evidence — the orphan's text has to *be* a line of a table on disk right now, so a truncated `.md` gets no discount and a row whose cell the user also edited still counts. Pinned in both directions by `consolidating_a_tables_rows_is_not_a_bulk_delete` / `a_truncated_file_gets_no_discount_from_the_table_exemption` / `a_row_the_user_also_edited_is_not_exempt`.

## Things to never do here

- ❌ Write IDs into the `.md` file (use sidecar)
- ❌ Delete a block in matching without recording in `orphans.log` first
- ❌ Advance `last_synced_hash` over content this call did not emit ops for (invariant 8)
- ❌ Match on similarity > 80% across **different parents** without warning
- ❌ Skip the property test in `roundtrip.rs`
- ❌ Use a different hash function in sidecar read vs write
- ❌ Drop an older sidecar version's read path when adding a new one (always backward read)
- ❌ Bump `SIDECAR_VERSION` for a field that is merely **additive**.
  Every already-shipped binary refuses the file, and downstream a refused sidecar reads as a missing one: fresh ULID per block, every ref handle rotated, duplicates on both sides of the sync.
  Use `#[serde(default)]` + presence-based detection instead
- ❌ Gate a feature on the sidecar version number when the field's presence already answers the question
- ❌ Build a `SidecarBlock` literal when `SidecarBlock::from_text` would do — that's how `content_hash` and `text` end up describing different revisions
- ❌ Block on a corrupt sidecar — fall back to "regenerate from op log" via `outl doctor`

## Reuse-first

This crate owns the **shared parsing and view primitives** every client needs (`char_to_line_col` / `line_col_to_char`, `block_to_rows`, `tokenize`, `slugify`, `derive_ref_handle`, …).
Clients should *wrap* these, not re-derive them.

When you add a primitive, pair it:
`char_to_line_col` already existed;
the recent `line_col_to_char` addition made the pair complete so `outl-tui::EditBuffer::move_up` / `move_down` could be 3-line wrappers instead of duplicating the line/column scan.
**Inverses, encoders/decoders, and parser/renderer pairs always ship together** so the next consumer doesn't have to re-derive half of one.

If you find a client (`outl-tui`, `outl-mobile`, `outl-actions`) hand-rolling something that's already here, move the call to your API and delete the duplicate.
The root [`CLAUDE.md`](../../CLAUDE.md#reuse-first) documents this at the workspace level, in full at [`docs/contributing.md`](../../docs/contributing.md#reuse-first-no-parallel-implementations).

## When you're done

1. `cargo fmt`
2. `cargo clippy -p outl-md -- -D warnings`
3. `cargo test -p outl-md`
4. `/roundtrip` to invoke the markdown-roundtrip-tester agent
5. Manual smoke: create a fixture md, render it back, diff
