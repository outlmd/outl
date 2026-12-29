# CLAUDE.md — outl-tauri-shared

Shared Tauri backend for the two GUI clients (`outl-desktop/src-tauri`, `outl-mobile/src-tauri`).
Before this crate existed, both clients kept near-identical copies of the same nine files and every fix was ported by hand twice — that drift is the bug this crate deletes.

## What lives here

| Module | Owns |
|---|---|
| `state.rs` | Wire DTOs every command returns (`BacklinksReply` also carries `backlinks_filter`, the filter that narrowed the reply and relabelled to current titles (the client sends it back as `base`), `saved_backlinks_filter`, the stored un-relabelled one, and `backlinks_total`, the direct backlinks before it): `PageView` (includes `backlinks_order: outl_config::BacklinksOrder`, serialized `"newest"`/`"oldest"`, the workspace value with the config default only when unset; **`section_folds` and `saved_backlinks_filter`** are `Option`s filled by the open commands only, through `PageView::with_view_prefs`, and `None` on mutation replies, stream batches and previews, so no client hydrates from them; **`backlinks` now always comes back empty from the open commands** — see `BacklinksReply`; **`md_ahead_of_log: Option<MdAheadOfLog>`** + **`md_ahead_of_log_checked: bool`** — see "A page that stopped syncing" below), `MdAheadOfLog` (`path` + `lines` + `sample` — why a page stopped syncing, in the shape a client renders), **`DroppedEdit`** (`block` + `kept_as?` + `message` — a keystroke whose target block had left the tree; the two constructors own the wording, never a client), `BacklinksReply` (the lazy `page_backlinks` reply: `backlinks` + `backlinks_order`, fetched off the page-open path because `backlinks_for_page` is an O(blocks) scan that used to block the first journal paint), `CreateBlockReply`, **`PasteReply`** (`view` + the host block's new `host_text` / `host_caret` — see "A paste rewrites the block being edited" below — + `new_id`, the last **root** a view-mode paste created), `WorkspaceSummary`, `BlockHit` (a `((…))` block-ref autocomplete hit — `handle` + `text` + `source_slug`), `ERR_LOADING` |
| `host.rs` | `AppHost` + `StorageRootProvider` — the two traits that absorb the one real client divergence (desktop storage root is `Arc<Mutex<Option<PathBuf>>>`, mobile is a plain `PathBuf`). `AppHost::backlink_index() -> Option<Arc<Mutex<Option<BacklinkIndex>>>>` is the client's pre-computed backlinks index slot (default `None`); `Some` lets `page_backlinks` serve `O(refs)` lookups and rebuild the `O(blocks)` index only when it's stale instead of re-scanning the workspace every navigation. `AppHost::disk_index() -> Option<Arc<DiskIndexSlot>>` (default `None`) is the slot for the shared disk index the read-only commands revalidate instead of rebuilding — see `disk_index.rs`; desktop wires it, mobile keeps `None` for retained memory (a 236 MB RSS build peak on 3,474 pages). `AppHost::projection_writer() -> Option<&ProjectionWriter>` (default `None`) is the client's off-thread `.md`+sidecar writer slot — see `projection.rs` below and "Async projection writes" |
| `helpers.rs` | `parse_node_id`, `parse_date`, `with_ws*`, **`reproject_stale_md(ws, root, page_id, context) -> ReprojectOutcome`** (every GUI open path calls it before reading a view off the `.md`; a thin DTO + log-line wrapper over `outl_actions::reproject_stale_md`, which owns both the refresh and the classification — see "A page that stopped syncing"), `build_page_view` (**does NOT compute backlinks** — it's on the first-paint AND post-mutation path, and `backlinks_for_page` is O(blocks); returns `backlinks: []`), `build_page_view_from_tree(workspace, page_id) -> Result<PageView, ActionError>` (projects the view straight from the in-memory tree via `outl_actions::project_outline`, no disk read; `warnings` always empty — feeds the async-projection commit path, see below), `storage_root_or_err`. The commit tail is **not** here any more — `finish_in_page*`, `TauriCommitHooks`, the backlink-index policy and the peer announce moved to `commit.rs` when this file crossed the size ratchet. There is no `compute_backlinks` here anymore — building the index from the in-memory `Workspace` (materializing every block's text under the workspace lock) was the freeze; the rebuild now happens in `commands/page_backlinks.rs::compute_backlinks_offloaded`, straight from disk. |
| `disk_index.rs` | `DiskIndexSlot` (`Mutex<Option<DiskIndexCache>>`), `with_disk_index(slot, barrier, root, read)` and `offload_with_disk_index(state, label, read)` — the one owner of **the `WorkspaceIndex` every read-only GUI command shares**. `resolve_embeds`, `resolve_page_embeds`, `search_blocks`, `list_open_tasks`, `journal_days_with_content` and `copy_block_ref` / `copy_block_embed` each used to run `WorkspaceIndex::build` (0.7-0.85 s on 3,474 pages, up to four per page open, [#690](https://github.com/outlmd/outl/issues/690)); they now wait on the projection barrier, then build or refresh an `outl_md::index_cache::DiskIndexCache` under the slot lock (~25 ms with nothing changed). A different root rebuilds; a host with no slot gets a one-shot build. **Revalidated, never invalidated**: no commit or reload hook touches the slot, so a writer that forgets it exists cannot make it stale. Nothing takes the slot while holding the workspace. `run_auto_run_blocks` is the one reader that takes the workspace lock *inside* its read, so the order is slot, then workspace |
| `offload.rs` | `run` + `locked` / `locked_mut` — the one owner of **getting a command body off the IPC thread**, and of why a non-O(1) body must be `async` (its module doc carries the `peer_status` crash that bought the rule). `locked*` are `with_ws*` against the slot's `Arc` rather than an `AppHost`, for a body already on the pool; `helpers::with_ws*` delegate to them |
| `projection.rs` | `ProjectionWriter` — a single background worker thread that serializes every `.md`+sidecar projection write and coalesces bursts (drains its queue into a dedup set, re-renders each queued page from the current tree via `apply_page_md_with_sidecar_guarded` (post-mutation write that refuses to delete unlogged content)). `spawn<R: StorageRootProvider>(workspace, root, report_failure) -> Self` starts the thread; `queue(&self, page: NodeId)` enqueues a page (best-effort, never blocks the caller), and `flush() -> Result<(), String>` reports whether every queued projection ahead of its barrier succeeded, and `barrier() -> ProjectionBarrier` hands an off-IPC reader a handle whose `wait()` returns once everything queued before it is written, without consuming the failure `flush()` reports. Every write happens under the workspace lock, same as every synchronous projection path, so `.md` and sidecar can never interleave with another writer — no torn pair, no sync corruption. A crash with queued writes leaves the `.md` briefly behind the op log, never a data loss: the op log is truth, next boot re-projects via `apply_page_md_with_sidecar_if_stale` + the orphan scanner, and peers sync ops over iroh, never the `.md`. Exported at the crate root as `outl_tauri_shared::ProjectionWriter` (and `ProjectionBarrier`). |
| `commit.rs` | What happens **around** a page mutation on the Tauri side: `finish_in_page` / `finish_in_page_with` / `finish_in_page_with_refresh`, the private `TauriCommitHooks` (this crate's `outl_actions::CommitHooks` impl), `BacklinkRefresh`, `invalidate_backlink_index`, **`reindex_backlink_page(state, workspace, page)`** (`BacklinkIndex::reindex_page_from_disk` on the host's slot, `O(one page)`, the GUI twin of the TUI's `reindex_backlinks_for_slug` — **reads disk, so the page's `.md` must already be projected**) and `announce_after_commit`. Split out of `helpers.rs`, which is argument parsing and lock acquisition and had no reason to own a pipeline. The refresh policy lives **with** the hooks rather than in a module of its own because it *is* steps 4 and 5 of that pipeline — see "One page's backlinks, not the whole index" below |
| `surface.rs` | `SURFACE` — which `outl_actions::refusal::Surface` this build words a refusal for, a `cfg` on the target rather than an `AppHost` method (the fact is a property of the build, not of the host's runtime state). Its own module because two bodies ask it — `commands/trash.rs`'s listing and `commands/backlink_edit.rs`'s ahead-of-log refusal — and a second `cfg` pair would be a second owner of what this build is, the one thing a `cfg` can never be caught disagreeing about |
| `commands/` | The command *bodies* (`asset`, `block`, `backlink_edit`, `history`, `page`, `page_open`, `peers`, `plugin`, `exec`, `shortcuts`, `theme`) — generic over `S: AppHost` except `theme` (pure functions, no workspace access). **`backlink_edit` is apart from `block` on a behavioural line, not a size one**: every body in `block.rs` acts on the page the user is looking at and may therefore *tolerate* a stale block id by re-targeting, and `edit_backlink_block` aims at a page the client is not showing and must **refuse** instead — one file is how a later reader merges the two. `commands/history.rs` owns `undo_page(page_id)` / `redo_page(page_id)` (RFC 0254 phase 1): moved here from `outl-desktop/src-tauri/src/commands/history.rs` — the stacks live in whatever `AppHost::history()` slot the client wires, so a host without one (the trait's own default) gets `"undo is not supported on this client"` instead of a panic, rather than the desktop-only registration mobile had before. `commands/theme.rs` owns `list_themes()` / `get_theme(name)` (RFC 0022): thin wraps over an `outl_theme::Registry` built from the built-ins plus `outl_config::theme_dir()`, so a user's own `.toml` theme reaches both GUI clients, moved here from the desktop crate so mobile can register the identical two commands instead of hardcoding palette values. `commands/asset.rs` owns **`open_asset(url)`** (resolves an `assets/…` link to an absolute path under `<root>/assets/` via `outl_actions::resolve_asset_path`, rejecting traversal / external schemes, then `open::that` launches the OS default app — outl never renders the file; read-only, no workspace lock; `Ok(None)` → "asset not found on this device yet"), **`read_asset_data_url(url)`** (the **inline image render** path — resolves the same `assets/…` link through `resolve_asset_path`, serves only a regular file (a FIFO / device node is rejected, since `metadata().len()` lies for those), reads it with a structural `Take` bound of 25 MB so a giant file can't be base64'd into the webview, guesses the MIME from the extension, and returns a `data:<mime>;base64,<…>` string the webview loads directly as an `<img src>`; the frontend only calls it for image tokens, non-image assets stay click-to-open via `open_asset`; the Tauri asset protocol is deliberately avoided since the workspace root is runtime-picked and can't be statically scoped; read-only, no workspace lock; `Ok(None)` → "asset not found on this device yet") and **`attach_asset(source_path, page_id, after_block_id?)`** (imports a file via `outl_actions::import_asset` — content-addressed copy into `<root>/assets/`, size-capped by `outl_config` `[assets] max_bytes` — then inserts a block carrying its markdown link through the shared `finish_in_page` commit path, after `after_block_id` or at the page end; returns the refreshed `PageView`). `commands/block.rs` owns **`copy_block_ref(id)`** and **`copy_block_embed(id)`**, which are one private `block_pointer` with a different writer: both resolve the handle the `WorkspaceIndex` **assigned** (never `derive_ref_handle`, which yields the deterministic 6-char form rather than the one collision expansion lengthened, so a derived token resolves to a *different block*), and both spell it through `outl_md::inline`'s `block_ref_token` / `block_embed_token` rather than a local `format!` — the `!` is the user's whole reason for picking one row over the other, and a client that built the embed by prefixing the ref would be a second owner of the syntax. Async because the index comes from the host's shared disk index (`disk_index::offload_with_disk_index`), which on a cold slot reads and parses every `.md` + sidecar in the workspace. Each returns a **string** and the client writes it to the OS clipboard (the desktop through `src/lib/os-clipboard.ts`, over the clipboard-manager plugin). `commands/block_refs.rs` owns `block_ref_counts(ids)` (one batched read of the shared disk index per outline, zero absent, an unparseable id skipped) and `block_ref_backlinks(id)` (lazy, `Vec<Backlink>`; the workspace lock is taken only for `list_pages` and released before the index is read); both are `outl_actions::block_refs` behind an IPC adapter. `commands/block.rs` also owns `split_block(page_id, id, char_offset)` (splits a block at the caret via `outl_actions::split_block`; `char_offset` is a codepoint offset the client converts from the textarea's UTF-16 `selectionStart`; tolerates a stale anchor exactly like `create_block`, degrading to an empty sibling via `create_after_or_append`). **`edit_block` reads the same `NotInTree` and does two things with it** — it re-targets through `create_after_or_append` to keep the text, **and** reports it as `PageView.dropped_edit` ([#473](https://github.com/outlmd/outl/issues/473)). Returning the error instead parks mobile on a Retry that can never succeed and stops the desktop ever applying the refreshed view; keeping the text *silently* is a new silence, since the end of a journal day is below the fold. An empty edit writes nothing and says nothing. When the **page** is trashed too nothing is written at all: `create_after_or_append` refuses before its `Op::Create`, which is what stops a junk empty block landing under a trashed parent on every keypress. **`commands/backlink_edit.rs` owns the whole cross-page family — `edit_backlink_block` plus `backlink_row_op` (the seven chords) and `create_backlink_sibling` (`o` / `O`) — and every one of them differs from its `block.rs` twin only in how it recovers.** `edit_backlink_block` propagates the `NotInTree` instead of re-targeting, because a backlink's `block_id` can be a transient `NodeId` and the append would move the user's text to the end of a page they are not looking at; it also refuses a source page ahead of its log, before anything is written, in `outl_actions::refusal::ahead_of_log_notice`'s own words — because **both GUI clients seed the draft from `link.source_block`, which `build_backlink_index_from_disk` built from the `.md`**, so on a frozen page the user typed over bytes the log does not hold. **`backlink_row_op` asks the same question for `ToggleTodo` and `MarkDone` and for nothing else**, and the criterion is `outl_actions::CrossPageWrite::computed_from_the_logged_text` — *is this op's result computed from the block's logged text*, never *is it structural*: those two read `block_text`, cycle a marker and write it back, so they have the text edit's corruption shape while the five `Op::Move`s name a node and converge whatever the local `.md` says. The criterion lives in `outl-actions` because the TUI gates on it too, and it was that same method implemented in both crates until it moved down — a drift between the two copies means one client refusing an operation the other performs, which costs user text. `BacklinkRowOp::shape` is this crate's half: the exhaustive mapping from a row op onto one of the three shapes, pinned by `each_row_op_declares_the_shape_of_the_write_it_performs` beside the `match`. `CrossPageWrite::TypedText` has no arm there on purpose — a text edit is `edit_backlink_block`, not a row op. The TUI's text edit deliberately does **not** ask at all, because `enter_insert_backlink` seeds its buffer from the op log (`outl_tui::actions::block::backlink_gesture` owns that side). The other nine took that recovery from the `block.rs` side until they were routed here: `create_block` resolves its anchor through `create_after_or_append`, which appended an empty block at the source page's end and answered `Ok`; six reported a stale id as `ActionError`'s `Display` (a ULID) while `outl_actions::refusal::stale_backlink_block_unchanged_refusal`, written for exactly that event, was called only by the TUI; and `move_up` / `move_down` / `indent` answer `Ok(())` when they find no sibling, so a stale id was a silent success — which is why the liveness gate is the module's own (`stale_row_block`), rather than each action's error. Liveness there means live **and under the row's page** (`row_is_live_on`: `outl_actions::is_live` plus `enclosing_page_id` equal to the row's page), because a child row names a block that a peer can move to another page while it stays live; the wording of the stale-row refusal is unchanged (`tests/backlink_row_ownership.rs`). It is asked **twice**: once before the ahead-of-log check (which *writes* on a merely-stale page, so a chord aimed at a deleted block used to rewrite a `.md` and then refuse) and again inside the commit, where a peer's delete can have landed in between and the workspace is in hand — `refuse_a_dead_row` owns that ordering and the TUI's argument for it. `BacklinkRowOp` is an exhaustive `match`, so a tenth chord cannot ship un-worded; `tests/backlink_row_ops.rs` is the net. Keep `edit_block` exactly as it is: unifying the two puts that append back on the cross-page path, which `tests/backlink_edit_strict.rs` pins in both directions — on a writer-wired host as well as the synchronous one, because `Some` is the only `projection_writer()` either client ships. It is a separate module for that reason and not only for the line count: every body in `block.rs` acts on the open page and may be tolerant of a stale id, and this one must not be. `commands/page_open.rs` owns the **open** commands (`async` via `offload::run`; its module doc says why), including `open_existing_page`, the one that never creates: lookup and view under one lock, `ActionError::PageNotFound` on a slug a peer deleted or renamed (the graph view's door, `tests/open_existing_page_command.rs`). `commands/page.rs` owns navigation, search, `delete_page` (calls `outl_actions::delete_page` + `remove_page_projection`, returns today's-journal `PageView` so the caller navigates away from the deleted slug), `page_backlinks(slug)` (the lazy backlinks fetch the frontend fires after the outline paints; the body lives in the sibling `commands/page_backlinks.rs`, which is a concurrency problem rather than page navigation: `compute_backlinks_offloaded` runs three phases off the IPC thread — a brief workspace lock for `list_pages` + this page's meta, an `O(blocks)` rebuild via `outl_actions::build_backlink_index_from_disk` when the host's `backlink_index()` slot is stale (reads the `.md` projection, touches no `Workspace`, holds **no** lock; when the host has no slot at all this is a one-shot from-disk build instead of the old direct workspace scan), then an `O(refs)` lookup under a brief lock (`look_up`), which also collects each direct hit's `Arc` subtree from `BacklinkIndex::subtree` (refcount bumps only) before the lock drops; `shape_reply`, after the locks drop, does the one deep copy per direct hit through `Backlink::with_children` **before** sorting, so a direct hit ships with its children (capped at `outl_actions::SUBTREE_MAX_DEPTH`), while namespaced hits still go through `Backlink::into_shallow`; returns `BacklinksReply`, which also carries the page's nested-pages rows — `namespace_children`, issue #275, derived from the page list phase 1 already read), and `set_backlinks_order(order, slug)` (writes the workspace's `outl-backlinks-order` through `outl_actions::view_prefs`, which converges between devices, and returns the re-sorted `BacklinksReply`, issue #142; `[display] backlinks_order` is only the default while no device has chosen). `commands/exec.rs` owns `resolve_embeds(handles)` and its `EmbedContent` DTO (`handle`, `text`, `page_slug`, `block_id`, `status`, **`children: Vec<outl_actions::OutlineNode>`** — the source block's subtree projected with tokens via `outl_actions::project_parsed_subtree`, empty for a leaf, capped at `outl_actions::SUBTREE_MAX_DEPTH` (4) to match the client render depth so deeper levels don't ride the IPC for nothing); one command serves **both** `((…))` inline refs (uses `text`) and `!((…))` embeds (uses `text` + `children`), so the desktop resolves refs and expands embed subtrees off one round-trip (issue #147); plus **`resolve_page_embeds(names)`** + `PageEmbedContent` (`slug`, `title`, `blocks`), its page-level twin for `![[page]]` (issue #190) — same `project_parsed_subtree` call and same `SUBTREE_MAX_DEPTH`, so an embed renders what the source page renders. Both are `async` with **no workspace lock** (index and page come off the `.md` projection, the index through the host's shared disk index so a page open that resolves embeds does not rebuild it per call) and are keyed by the **name/handle as written**, never the slug, because the renderer holds `token.value`; an unresolvable one is **omitted**, so the client falls back to the raw token instead of drawing an empty page. Name → page is `page_for_name`: the read-only, non-creating rungs of `outl_actions::resolve::resolve_or_create_by_name`'s ladder (literal slug → `slugify(name)` → `by_title`, which owns title-beats-alias) |
| `commands/open_with.rs` | `open_external_file(source_path)` — the OS "Open With → outl" import. A path + lock adapter only: normalise the string (`file://` URL or plain path, via `helpers::normalize_picker_path`), read the file **before** taking the workspace lock (the bytes are not workspace state), then run create + import as one `finish_in_page_with` commit. An import dirties **two** pages (the new one, and today's journal which gains the `[[ref]]`), so the command projects the journal itself afterwards — the same shape `move_block_after` uses for a cross-page move, and for the same reason: `commit_page` is scoped to one page. Every policy question — the `open-in/` namespace, the `source::` rule that makes re-opening navigate instead of duplicating, the extension / size / UTF-8 refusals — is `outl_actions::open_with`'s. Registered by **both** clients (`open_with_commands!`); only the desktop has an OS association delivering paths, which is `Capability::OpenExternalFile` = `Missing` on mobile |
| `commands/link_append.rs` | `deep_link_append_status` / `_confirm` / `_cancel` + `LinkAppendStatus` (tagged on `state`: `pending` / `existing` / `trashed`) and `LinkAppendLanded` (`view` + `block_id`) — the answer to an `outl://daily/…?append=…&key=…` link. An IPC adapter over `outl_actions::link_append`; every command takes **only a nonce**. Registered by both clients through `link_append_commands!` (`wrappers/link_append.rs`, its own file because `catalog.rs` is full); TS mirror in `@outl/shared/api/link-append`, pinned in `wire_types.rs`, `wire_enums.rs` and `ts_parser::MIRROR_FILES`. See "A link that proposes a block" below |
| `capture_inbox.rs` | `drain_capture_inbox` — the only path from a capture inbox (RFC 0363) into the workspace, over **both** inboxes: the one a mobile shell exported in `OUTL_CAPTURE_INBOX` (iOS App Group container, Android `filesDir`) and the open workspace's own `.outl/captures`, which is what `outl capture` writes. A client registers it once and gets whichever of the two its platform has — iOS only the first, the desktop only the second, Android both, and `mobile_inbox` is the `#[cfg]` that makes that true rather than aspirational (the env arm used to run everywhere, so on a desktop anything able to set the app's launch environment could aim the drain at a folder the user never chose). Policy (which day, which order, idempotency) is `outl_actions::capture`'s; what lives here is the page projection and the `CaptureDrainDto` the frontend refreshes from. A **read-later** link never blocks the drain: see `read_later.rs` and "A link that needs fetching" below |
| `read_later.rs` | `ReadLaterJobs` + the `ReadLaterHandler` trait (`PluginService` implements it; a test steps in with a fake) — the fetch half of a read-later capture. The drain asks `verdict_for` per link, which never blocks and never touches the network: it answers the parked verdict, `Keep` while a worker runs, or `Fallback` when the handler cache says no plugin handles read-later. One worker thread, started through `FirstPaintGate::on_open`, runs `outl_plugins::read_later::prepare` (blocking, up to 60 s) and `PluginService::read_later`, and parks `Handled` / `Fallback` for the **next** drain. `webview_drain_wake` is the wake both clients install, so the next drain is not a focus change away. Held in `AppState::read_later: Option<_>` and reached through `AppHost::read_later()` (default `None`: every link is a plain line) |
| `reminder_runtime.rs` | `take_due(state) -> Vec<ReminderDto>` — a thin DTO wrapper over `outl_actions::take_due`. The fired log and the due-scan live in `outl-actions`, not here: the TUI delivers too (OSC 9) and cannot depend on this crate, so keeping them here would have made the Tauri clients the owners of something every client needs. What's left is pulling the config + workspace off the `AppHost` and mapping to `ReminderDto`. |
| `commands/reminders.rs` | `list_reminders` / `reminder_settings` / `set_reminder_settings` / `snooze_reminder` / `clear_reminder_snooze` / `set_block_remind` / `mark_block_done` / `parse_remind_rule` / `format_remind_rule` + the `ReminderDto` / `ReminderSettingsDto` / `RemindFieldsDto` wire shapes. The last pair is an **authoring** surface, not a second grammar: `RemindFieldsDto` is a `remind::` rule flattened into what a form binds to, and the two commands are `outl_md::remind`'s `parse_remind` / `format_remind` across the bridge — a webview that read or wrote the rule text itself would be the second owner. `format_remind_rule` **refuses** a field set the grammar cannot express rather than correcting it, and re-parses its own output before returning, because a silently rewritten rule is a reminder that fires at a time the user did not pick. Registered through `wrappers/reminders.rs` (its own file now, the `trash.rs` reason: `catalog.rs` was at its ceiling). `mark_block_done` sets DONE outright via `outl_actions::todo::set_todo`, never `toggle_todo`: a rule can sit on a block with no marker, and one toggle there lands on `TODO`, so the reminders list's "mark done (cancels the reminder)" button used to arm the nag instead of cancelling it. `set_reminder_settings` exists because mobile has no settings screen: it reads `config.toml` and writes back only the two reminder keys, so it can't clobber a hand-set timezone or relay URL. Times cross the bridge as ISO-8601 **local** strings, not epoch numbers — the backend already resolved them in the configured timezone (`outl_actions::clock`), and re-deriving a local time from an epoch in JS reintroduces exactly the bug that module exists to fix. `snooze_reminder` takes no page id because it touches no `.md`: the snooze lives only in the op log. |
| `commands/telemetry.rs` | `get_telemetry_enabled` / `set_telemetry_enabled` — the crash-reporting opt-out (RFC 0377). Pure config I/O, and the **only** writer of `[telemetry] enabled`: the desktop's flat `Settings` restores that section from disk on every modal save, the same split `backlinks_order` has from `set_backlinks_order`. The setter returns the **saved** value, so a client moves its switch only after the write lands. Both clients register it, which here is not a convenience — reporting is on by default, so a client without the pair has no opt-out (`Capability::CrashReportingOptOut`). Its module doc carries why there are no unit tests |
| `commands/insert.rs` | `list_insert_commands()` / `resolve_insert_command(name, args)` + `InsertCommandDto` — the text-inserting slash commands (`/date-today`, `/time-now`, `/week-num`). Pure over `outl_actions::insert`, no workspace and no lock, same shape as `theme`. **The clock is read here, not in the client**: the instant has to resolve in the configured `[calendar] timezone`, and a webview's `new Date()` is the browser's zone — the same mistake the reminder DTOs avoid by crossing the bridge as local strings. The error is the catalog's own wording |
| `commands/shortcuts.rs` | `list_shortcut_bindings()` / `list_action_support()` + the `SupportDto` / `ActionSupportDto` wire shapes — the `(chord, action)` catalog and the per-client support matrix (root `CLAUDE.md` invariant 12). Moved here from `outl-desktop` so mobile registers the same two commands: a client can only tell the user *where* an action exists if it can read the matrix on the device asking. Pure functions over `outl_shortcuts`, no workspace access |
| `commands/timeline.rs` | `page_timeline` + the `PageTimelineDto` / `TimelineEventDto` wire shapes — a page's history, read out of the op log (issue #241). **Read-only**; there is no restore counterpart, on purpose (see `outl_actions::timeline`). `TimelineEventDto` is deliberately **flat** with `change` as a string tag saying which optional fields are meaningful. It is not a discriminated union and nothing narrows on it, but a reader switches on one field instead of unwrapping a nested enum, and `@outl/shared` renders it directly. `total` is the count **before** the limit, never `events.len()` — a capped list that reports its own length as the total reads as the whole history. `limit: Some(0)` is read as the default rather than as "no events", so a client that forgets the field gets a usable panel instead of an empty one. Registered by **both** clients now (`timeline_commands!`); mobile mounts it as `HistorySheet.tsx` from `PropertiesSheet`, so `Capability::PageHistory`'s mobile column is `Full` — see "One command surface, not two". |
| `commands/trash.rs` | `list_trash` / `restore_trash_entry` + `TrashEntryDto` / `RestoreTrashReply` — reading a deletion back (issue #287). Every verdict is `outl_actions::trash`'s: `refusal` rides each row so a listing cannot offer a restore the mutation declines, and the mutation re-asks `refusal_for` under its own lock because that verdict reads the live tree and can go stale. Both answers are the same `ActionError::to_string()`, so a client renders them and writes neither. `list_trash` is `async` (it folds every deletion's parent trail); `restore_trash_entry` resolves the landing page *before* mutating, since `commit_page` is scoped to one page and a trashed node's ancestor walk reaches the trash root. Registered by **both** clients (`trash_commands!` in `wrappers/trash.rs`, its own file because `catalog.rs` is full); desktop reads it in `TrashPanel.tsx`, mobile in `TrashSheet.tsx`, and `Capability::Trash` records both |
| `commands/graph.rs` | `graph_snapshot(focus?, depth?, journals?) -> outl_actions::PageGraph` — the page graph the desktop's `GraphPanel.tsx` draws. **It decides nothing about links**: edges, `tag` and `degree` are `outl_actions::BacklinkIndex::page_graph`, the local graph is `PageGraph::neighborhood` (`depth` defaults to 1, clamped `1..=3`; an unknown `focus` is an empty graph, never an `Err`; `journals: false` runs `PageGraph::without_journals` **before** the walk, keeping a journal `focus`). What it owns is *which index*: the host's cached slot, through `commands/page_backlinks.rs::with_backlink_index`, the one owner of the warm-index dance `compute_backlinks_offloaded` also calls (workspace → index lock order, three retries, the `generation_of` install guard, the projection barrier, the one-shot fallback for a host without a slot). So a cold graph pays the `O(blocks)` build once and leaves it for the backlinks panel, a warm one reads no disk, and a commit's `invalidate_backlink_index` moves both. `async` via `offload::run`; the fold runs under both locks (it *is* the lookup, ~1 ms at 620 pages, ~8 ms at 2,900 in release). `tests/graph_snapshot_command.rs` pins the shared slot; `tests/backlinks_commit_deadlock.rs` races it against commits. Registered by **both** clients through `graph_commands!` (`wrappers/graph.rs`, its own file because `catalog.rs` is full); mobile has no graph UI, and `Action::OpenGraphView` / `OpenLocalGraph` record it as `Missing`. TS mirror in `@outl/shared/api/graph`, pinned in `wire_mirrors.rs` |
| `commands/page_merge.rs` | `rename_page` / `merge_pages` + `RenamePageReply` (tagged on `status`: `renamed` or `exists`) and `MergePagesReply`. The policy is `outl_actions::rename_page` / `merge_pages` (RFC 0557); this is the IPC tail, in `outl page rename`'s order: **every** slug in `report.touched_pages` re-projected, then the stale projection removed **last** and only once the landing page projected. A taken name is a typed `Exists` reply with nothing written, never an `Err`. Not `commit_page`: it carries one page, and a rename or merge touches N; the module doc says which steps run once and which per page, and why undo stacks are cleared rather than recorded. Registered by both clients through `page_merge_commands!` (`wrappers/page_merge.rs`, its own file because `catalog.rs` is full); TS mirror in `@outl/shared/api/page-merge`, pinned in `wire_mirrors.rs` and `wire_enums.rs` |
| `commands/backlink_filter.rs` | `set_backlinks_filter(slug, base, filter) -> BacklinksReply` (the synced three-way merge: `base` is the filter the client was looking at, `filter` the edited one, and only the difference lands on the stored value; a clause naming this page is refused with the `BacklinkFilterError` sentence; returns the re-filtered reply) and `backlink_facets(slug) -> Vec<BacklinkFacet>` (candidates counted over the unfiltered hits; only the popover asks). The filtering is `outl_actions::backlinks_filter` and the persistence is `outl_actions::view_prefs`; `page_backlinks.rs`'s `backlinks_reply` is the one entry for `page_backlinks`, `set_backlinks_order` and `set_backlinks_filter` |
| `commands/backlink_index_slot.rs` | `with_backlink_index`: the one way to read the host's cached backlinks index (workspace → index lock order, retries, generation check, projection wait), shared by `page_backlinks`, the graph and unlinked references. `IndexNeed::Unlinked` treats a plain cached index as stale and rebuilds it with the unlinked half; nobody else pays for that scan |
| `commands/unlinked_references.rs` | `page_unlinked_references(slug) -> PageUnlinkedReferences { references, total }` (page's backlinks order, capped at `UNLINKED_REFERENCE_CAP`, off thread) and `link_unlinked_reference(target_slug, source_slug, block_id) -> PageView` (refuses a dead row, a page ahead of its log and a gone mention with no op; otherwise one `Op::Edit` and a `PatchPage` refresh). Matching and rewriting are `outl-actions`'. Wired by `unlinked_references_commands!` (`wrappers/unlinked_references.rs`) |
| `commands/view_prefs.rs` | `set_section_folded(section, folded) -> SectionFolds` (the workspace-wide section fold, written through `outl_actions::view_prefs` with no projection and no backlink-index drop, then announced) and `write_filter` (the bounded compare-and-set loop for the filter: reconcile with no lock, write under a brief lock, re-reconcile on `Stale`). Everything here is synced view state ([RFC 0683](../../docs/rfcs/0683-synced-backlinks-view.md)) |
| `commands/subtree_budget.rs` | `SubtreeBudget` — how `page_backlinks` spends `SUBTREE_NODE_BUDGET` (2,000 nodes) as a **prefix** in display order: the first hit whose subtree does not fit closes the budget for every hit after it. Split out of `page_backlinks.rs` for the size ratchet; the constant itself stays there. Filtered-out rows never reach it |
| `commands/tasks.rs` | `list_open_tasks` — the `AppHost` lookup plus the offload, and nothing else. The selection, the ordering and the `OpenTasks` / `TaskHit` shapes moved to [`outl_actions::tasks`] so the TUI could reach them ([#454](https://github.com/outlmd/outl/issues/454)); this module re-exports them, which is what keeps `tests/wire_mirrors.rs` resolving. `async` because the index comes from the host's shared disk index, whose cold build reads and parses every `.md` in the workspace |
| `workspace_open.rs` | `open_workspace_at` / `reconcile_orphan_md` primitives, plus **`WorkspaceGuards`** (the shared `<root>/.outl/.lock` + exclusive `<root>/ops/.lock-<actor>` flocks, held for as long as the workspace is open — see "Workspace locks" below) and **`load_or_create_actor(local_dir)`** — a thin wrapper over `outl_core::DeviceStore::device_actor`. Both GUI clients keep a **device-wide** actor (`<local_dir>/actor`: `~/.config/outl` on desktop, the app sandbox's data dir on mobile) rather than the per-workspace one the CLI / TUI resolve, because the `HlcGenerator` is bound at app start, before a workspace is picked. That is safe precisely because `local_dir` is outside every workspace — it never rides the file-sync surface, so the cross-device actor collision described in `outl-core/CLAUDE.md` → "Actor id is device-local" cannot reach it. **Never move this file into the workspace.** Its `boot` no longer writes the snapshot: `snapshot_after_first_paint` does, off the launch path, and it asks `Workspace::snapshot_refresh_due` **at that point** rather than carrying a verdict from `boot` — sync ingest appends without going through `Workspace::apply`, so the delta can grow in between. Asking at all is what the local `!booted_from_snapshot()` used to get wrong: it covered only the full-replay half, so an adopted snapshot was never refreshed and the delta the next open replays grew without bound (488,651 ops on a real 722,943-op workspace: a 9.1s open here, a jetsam kill on iOS). See `outl-core/CLAUDE.md` → "`Workspace::snapshot_refresh_due` is the single owner", and [The interactive phase](#the-interactive-phase) in this file. |
| `page_preview.rs` | `emit_today_journal_preview(app, root)` — today's journal read straight off disk **through `outl_actions::read_page_outline_readonly`**, because this runs before `open_workspace_at` installs the workspace guards and the ordinary read renames a legacy sidecar, **before** the workspace opens, emitted as `page-preview`. The `.md` is the projection of exactly the page the user is waiting for and the sidecar carries the block ids, so the pair costs 0.6-1.3 ms whatever the graph holds. Four rules, each of which was the alternative: the preview is never editable, and nothing on the wire says so because nothing on the wire could — the guarantee is that `@outl/shared/boot`'s `<PreviewOutline />` has no interaction in it at all, where a flag is a claim a client can ignore; it is best-effort and silent (a fresh workspace and a day with no journal are `None`, never an error); `md_ahead_of_log_checked` is `false` so it cannot clear a client's sticky banner; and the page id is **derived** via `NodeId::from_slug`, so swapping the preview for the real view does not remount the outline under the user. The payload is a plain `PageView`, not a wrapper: a `{ view, editable: false }` shape would have been a second, weaker statement of what the renderer already guarantees by having no interaction in it |
| `first_paint.rs` | `FirstPaintGate`: what waits for the first frame, and what is allowed to. `on_open(label, job)` queues (or runs, once open); `painted()` opens it; **`arm_deadline(d)` is the host's obligation, not an option**, because the painted signal comes over IPC, so a webview that fails to report would otherwise be an app that syncs with nobody, silently. Jobs run in registration order on one thread, off the caller's, because `painted()` arrives on the IPC thread. **The one exception is `on_open_or_expedite(label, job)` + `expedite() -> Expedite { Released, Pending, AlreadyRan }`**: a job registered that way can be released by a background window (mobile registers only the iroh start signal so), runs exactly once whichever of paint, deadline and request comes first, and an early release runs **inline on the requesting thread**, so the job must be a channel `send`. A request made before the job registers is remembered (`Pending`). See "The interactive phase" below |
| `boot_ready.rs` | `WorkspaceReady` — a latch with a blocking wait, so "is the workspace open yet" is asked once and waited on instead of polled. `publish()` is the opener's, after the slot is filled. `wait(timeout)` blocks, so a command calling it belongs on the blocking pool. It also latches a **failure** (`fail`, `failure`, `record_panic`, cleared by `publish`; `wait` wakes on it and returns `false`), carried by the `WorkspaceOpenFailure { path, reason }` DTO, so a failed open is not an endless wait (#717). A panic **after** `publish` is logged and not latched: the opener body keeps running (interactive phase, gate registration), and an error screen over an open workspace would never clear. It runs the opposite direction from `FirstPaintGate` and is deliberately not folded into it |
| `commands/boot.rs` | `boot_mark(name)` + `wait_workspace_ready(timeout_ms)` + `workspace_open_failure` (the reason the opener failed, one mutex read, no workspace lock; its TS mirror is `@outl/shared/boot`'s `WorkspaceOpenFailure`, pinned in `tests/wire_mirrors.rs`), plus `BOOT_MARKS` — the four launch milestone names, a **wire contract** with `@outl/shared/boot` (pinned by `tests/boot_marks.rs`) and with CI. `boot_mark` does two jobs on purpose (record the milestone, release the gate on `first_content`) because they are the same fact and splitting them gives the backend two opinions about when a launch finished |
| `ops_watermark.rs` | Whether the op log on disk has moved since this process last read it — a `(file name, length)` pair per `ops-*.jsonl`, **excluding this device's own**. `read_needed` returns an opaque `Watermark` or `None`; `note` records it after the read lands. Append-only means a landed op always grows its actor's file, so a set of unchanged lengths means nothing was written. See "A reload with nothing to read is free" below |
| `workspace_reload.rs` | `reload_workspace_into` — the reload **both** clients run (`replay_from_disk` off a blocking pool thread, then publish only a tree that is not missing a local op), plus `publish_replayed` (the retry/compare/swap core, split out so a test can supply a replay that lands an edit inside the window) and `RELOAD_ATTEMPTS`. See "A reload publishes only what it cannot have dropped" below |
| `iroh_sync.rs` | `start_with_reload_bridge` — bridges a started transport's two signals to Tauri events. Building one belongs to `outl_sync_iroh::build_transport` (config gate, identity, peers, relay, **and the device endpoint lease** — one endpoint per device, first process in wins); each client calls it with its own identity path and handles `EndpointBusy` / `Disabled` by staying on its watcher. |
| `plugin_service.rs` + `plugin_thread.rs` | `PluginService` — the dedicated plugin thread (Boa `Context` is `!Send`), parametrized by client id + capability set + `StorageRootProvider`. Also the page-view requests (`page_view(slug)`, which asks the page's `type::` straight off its node and renders only on a match, never a snapshot per open; `bridge_command`) and the read-later ones (`read_later(event)`, `has_read_later_handler()`). `read_later_handler_cached()` is the plugin thread's answer from its last load, readable from the IPC thread without a round trip, and `None` (not `false`) until the first load. **Bootstrap and timers** run on this thread too: bootstrap right after every fresh host load, timers when due (`due = load + every`, missed ticks collapse into one run). Timers run only with plugins loaded, the app foreground (`PluginService::set_foreground`, mobile) and a workspace open (`timers_may_run`, in `plugin_thread/background.rs` with the `Background` runner); when any is false the loop waits `MAX_WAIT` instead of the overdue due time, or `recv_timeout(0)` would spin. Background runs never toast: results are logged, and the `PluginRunNotifier` fires only when ops were applied or errors came back |
| `plugin_dto.rs` | Plugin wire shapes (`PluginCommandDto`, `ToolbarButtonDto`, `PluginPageViewDto`, …) and the two `#[serde(skip)]` riders of a run: `projection_errors` and `undo` (the on-screen page's render before and after the apply) |
| `plugin_thread/runs.rs` | Every run the thread makes against the workspace: `run_command`, `run_sync_hooks`, `run_bridge_command`, `run_read_later`, `page_view`, and `reproject`. See "A plugin run never holds the workspace" below |
| `wrappers/` | The one declaration of the Tauri command *surface*. `wrappers/mod.rs` holds the `tauri_commands!` generator; `wrappers/catalog.rs` holds one `*_commands!` macro per command module (`wrappers/graph.rs`, `trash.rs`, `page_merge.rs`, `backlink_filter.rs` and `view_prefs.rs` are separate files because the catalog sits at its size ceiling; `view_prefs_commands!` declares `set_section_folded`, and **both** GUI clients register it). A client's `commands/<module>.rs` is now a single macro invocation (`outl_tauri_shared::block_commands!(crate::state::AppState);`). **A client takes a whole module or none of it** — see "One command surface, not two" below |

## Workspace locks

The Tauri clients used to take **neither** workspace lock, which made a running GUI invisible to every other `outl` process on the machine.
`outl compact --apply` answers *"is anyone in this workspace?"* by taking `<root>/.outl/.lock` exclusively; a GUI holding nothing let that gate pass, and compaction then renamed a rewritten `ops-<actor>.jsonl` under a live client still holding in-memory byte offsets into the pre-compaction layout — "a silently dropped op on every index-driven read", in compaction's own words.
`JsonlStorage::append_ops`'s stated precondition ("the SINGLE writer for its own actor file, guarded by `ActorWriteLock`") was false for the same reason.

`open_workspace_at` now takes both, through `outl_core::lock`, and is the **single writer** of the client's `workspace_guards` slot:

- shared `WorkspaceLock` first, then exclusive `ActorWriteLock` — the order `outl_ws::open_with` uses and the order compaction checks them in;
- the guards are installed only **after** the open succeeds, so a failed open never parks a lock on a workspace nobody has open (compaction would then refuse forever with nothing running);
- installing them is what drops the previous workspace's, so switching roots releases the old one with no client-side sequencing.
- the client's `BackupRoot` is pointed at the new root at that same moment, for the same reason: a failed open must not aim the automatic backup at a workspace nobody has.

**Never acquire or drop one of these from a client crate.** A second opinion about who holds the workspace is the defect this replaced.

**Lock ordering.** Both acquisitions are non-blocking `try_lock_*`, and both happen at open time — outside the process-wide `workspace` `Mutex`, and outside `ProjectionLock` (the *blocking* `flock` on `pages/.<name>.md.lock` that `apply_page_md_with_sidecar_guarded` takes under the workspace mutex). They add no wait-for edge to the existing `workspace` → `ProjectionLock` path. Keep it that way: a blocking cross-process lock taken above the workspace mutex would turn today's unbounded stall into a deadlock.

**A contended actor lock refuses the open; it does not fall back to an ephemeral actor.**
`outl_core::resolve_write_actor` is right for the CLI and TUI and unavailable here: a GUI's `HlcGenerator` is built in `setup()`, before a workspace is picked, so swapping only the *storage* actor would leave two live generators on one actor id — identical `(time, counter, actor)` triples, which is op identity, so `Workspace::apply`'s dedup silently drops one of the two ops.
Making the fallback available means making the client's `HlcGenerator` swappable at workspace-open time (a plain field on both `AppState`s today, read from ~56 call sites); that is client-side work, tracked separately.

Re-picking the workspace already open is handled inside `acquire_guards`, not by the caller: a POSIX `flock` belongs to an open file description, so a second `open` + `LOCK_EX|LOCK_NB` of `ops/.lock-<actor>` fails *inside the process that already holds it*.
It answers that case with `GuardClaim::Retained` — the locks this process already holds *are* the locks the re-pick needs, so nothing is released and nothing is retaken.
**Not** release-then-retake, which is what it used to do: every step after the claim can fail, and on failure the caller keeps the old `Workspace` published (`set_workspace` returns early) with its locks already gone — compaction then passes its gate and rewrites `ops-<actor>.jsonl` under a live client holding byte offsets into the old layout, which is the corruption the guards exist to prevent.
Pinned by `a_failed_re_pick_keeps_the_locks_it_could_not_replace`.

**The regression net** is `tests/workspace_locks.rs` — compaction refuses while a GUI is open and runs once it closes, a contended actor refuses rather than sharing the file, a refused open strands no lock, a re-pick does not refuse itself, a switch releases the old root, and a running GUI does **not** lock the TUI or MCP server out (the workspace lock is shared on purpose).

## Background passes yield, they do not race

A batch pass on a worker thread is **not** automatically invisible.
The UI reads the same disk to paint and waits on the same workspace mutex, so a pass that saturates either freezes the app whatever thread it runs on.
The premise is about the *device*, not thread count.

[`reconcile.rs`](src/reconcile.rs) owns the boot sweep both clients run; its module doc carries the per-phase numbers, the two phases that cannot be chunked, and why.
Three rules:

- **Yield in proportion to the work**, *outside* the lock (`workspace_open::yield_to_user`) — sleeping while holding it is the same stall with extra steps.
- **Take the lock with `try_lock`, and retry the unit — never skip it.**
  `parking_lot` is only *eventually* fair, so `lock()` can hand a background pass a mutex a command waited longer for; a `continue` on a busy lock steps over the page for good.
- **A phase that cannot be chunked waits out the launch window** rather than being chunked anyway (one unbroken 407ms hold on desktop, **2,557ms** on mobile, inside the first second → two windows of ≤234ms, nine seconds in).

What is **not** the answer: dropping the sidecar `fsync`.
On a `CURRENT_PIPELINE_VERSION` bump that is 2,827 files, **24.7s at 8% CPU**; dropping it reaches 0.3s and trades the one failure the project cannot afford — a rename landing before its data leaves a sidecar of garbage, read as missing, minting a fresh ULID per block, duplicating the page and breaking every `((blk-…))` handle.

## Async projection writes

`finish_in_page_with` (the tail every mutating command calls to build its reply) branches on `state.projection_writer()`:

- **`Some(writer)` (async path, both GUI clients today):** `writer.queue(page)` hands the page off to the background thread.
  The reply's `PageView` is built straight from the tree via `helpers::build_page_view_from_tree` (`commit.rs` is the caller) — no disk read, no render on the IPC thread.
  **"No disk read" is this branch's property, not the commit's**, and the two bullets are not a complete census:
  `BacklinkRefresh::PatchPage` projects inline even here, because the backlink patch reads the `.md` that write produces (see "One page's backlinks, not the whole index").
- **`None` (sync fallback):** the page is projected inline via `apply_page_md_with_sidecar_guarded` and the reply is read back **off the `.md`** via `build_page_view`, not from the tree.
  Either way a refusal annotates that successful `PageView` instead of falsely turning an already-persisted mutation into an error — the annotation is asked outside the branch, so the one path that can fail inline on a writer host still reports.

Either way, the undo snapshot (`HistoryStacks`) still renders the pre/post `.md` under the workspace lock — that render is needed for the diff regardless of who writes the projection to disk.

**`commands/history.rs`'s `step_history` (`undo_page` / `redo_page`) calls `ProjectionWriter::flush()` before it does anything else, whenever one is wired, and aborts without moving the history stack if any queued projection was refused.** Its restore (`outl_actions::restore_page_md`) writes the snapshot straight to the page's `.md` and reconciles it against whatever sidecar is *currently on disk* — and `finish_in_page_with`'s async path only ever queues that sidecar's write, never waits for it. Undo right after an edit, with nothing forcing the queue to drain first, let `reconcile_md` match against a stale or entirely absent sidecar and create a **duplicate block** instead of replacing the edited one — a real content-corruption bug a user could hit with an ordinary fast `Cmd+Z`, caught by `outl-tauri-shared/tests/history_command.rs`'s `undo_immediately_after_an_edit_does_not_duplicate_the_block` (RFC 0254 phase 1, fix round 3). The call happens *before* `with_ws_mut` takes the workspace lock — `flush()` blocks until the worker acks, and the worker needs that same lock to drain a page write queued ahead of the flush, so calling it from inside the lock would deadlock the two against each other. Cost: `flush()` drains the **whole** queue, not just the page being restored, so an undo issued right after a batch that dirtied many pages (a large paste, a plugin's `sync_hooks` sweep) waits for all of them, not one — for the ordinary one-edit-then-undo case this is one extra render+hash+write, the same order of cost `restore_page_md` already pays a line later.

A client that wires `AppHost::projection_writer()` to `Some` **must** spawn the `ProjectionWriter` at boot with the same `Arc<Mutex<Option<Workspace>>>` every command locks, or the queued writes race a different workspace instance.
`tests/projection_view.rs` asserts the tree-built view and the `.md`-built view agree — if you change either path, keep both in sync.
The shared page lock serializes cooperating outl writers around each `.md` + sidecar transaction. Because external editors do not honour advisory locks and pathnames have no portable atomic compare-and-swap, guarded writers also re-read the `.md` immediately before replacement and refuse if its bytes changed after authorization; the remaining read-to-rename interval is an unavoidable filesystem limitation, not something the lock is claimed to close.

## One page's backlinks, not the whole index

Every commit used to call `invalidate_backlink_index`, which drops the host's whole cached index, so the next `page_backlinks` re-reads and re-parses **every** `.md` in the workspace.
That is the right policy for a mutation whose reach this crate cannot bound (a paste, a cross-page move, a template, a plugin sweep)
and the wrong one for editing text through a backlink row, which is the daily `#fup` flow and dirties exactly one page.
On a 2,500-page graph that is root [`CLAUDE.md`](../../CLAUDE.md#critical-invariants-never-violate) invariant 15's third question asked of a path about to get much hotter.

`BacklinkRefresh` is which of the two a commit takes, and `finish_in_page_with_refresh` is where it is said.
`DropAll` is the default and every existing caller keeps it; `PatchPage` keeps the index and patches the one page through `reindex_backlink_page`.

Three things about `PatchPage` that are not preferences:

- **It is taken at the end of `project`, not in `invalidate_backlinks`.**
  The pipeline's backlink step is step 4 and the projection is step 5, and the patch reads the `.md` that step writes — so patching in step 4 would file the text from *before* the mutation, silently.
- **It forces a synchronous projection**, even on a host wired for async writes, for the same reason.
  The alternative is `ProjectionWriter::flush()`, which costs the same one-page write **plus** whatever else is in the queue, so this is the cheaper of the two ways to have an `.md` on disk.
  A cross-page commit therefore pays one page's render + write on the calling thread and saves the next `page_backlinks` an `O(blocks-in-workspace)` rebuild.
- **A refused projection falls back to dropping the index.**
  There is nothing to patch from, and an index describing a page this process could not read is worse than no index.

## The interactive phase

`boot` no longer writes the snapshot, and the opener no longer starts sync, the watcher or the orphan sweep.
All four wait for the frontend's `first_content` mark, through `FirstPaintGate`.

`workspace_open::snapshot_after_first_paint` is the snapshot half: it asks `Workspace::refresh_snapshot_in_background` **at that point**, not with a verdict carried from `boot`, because sync ingest appends to `ops-*.jsonl` without going through `Workspace::apply`, so the delta `snapshot_refresh_due` measures can grow in between.

A background window is the one thing that may release a job early, and only a job registered with `on_open_or_expedite`.
Mobile registers the iroh start signal that way, after the opener finished, and leaves `snapshot_refresh` and `orphan_reconcile` on `on_open`.
`expedite()` before that registration returns `Pending` and is remembered, so an early request can never overtake the open.

Why each one waits, what deferring the watcher costs and how that window is closed, and why mobile's `open_done` channel is *not* replaced by the gate: [`docs/boot-performance.md`](../../docs/boot-performance.md).

Two rules a client has to keep:

- **A host returning `Some` from `first_paint_gate()` must have armed the deadline.**
  The gate cannot do it for them: it is constructed before the client knows its own timings, and a gate that armed itself would make the number invisible at the call site where it is a judgement.
- **A job registered on the gate is a `spawn`, not the work.**
  They run in sequence on one thread, so a job that blocks delays the ones behind it.
  A job given to `on_open_or_expedite` is stricter still: it can run inline on the caller of `expedite()` (an FFI entry point on a background window), so it is a single channel `send` and nothing else.

## A reload with nothing to read is free

A reload exists to pick up ops somebody **else** wrote, and it is O(whole log).
On a real workspace that is a 48 MB snapshot decode, a delta replay and 169,037 nodes rehydrated: 271-317 ms, measured on the running app.

Mobile's poll (`Journal.polls.ts`) runs `syncNow` then `reloadWorkspace` on a timer and has no way to know whether the pass delivered anything.
On a device whose peers were unreachable, that full rebuild therefore ran **every tick, forever, while the user typed** — three of them inside the first seven seconds of a launch, with `delta_ops` identical across all three.
Nothing had arrived. That is the journal that never stops looking like it is loading.

The guard is in the backend, not in the poll, because a reload with nothing to read should be free for **every** caller.
`ops_watermark::read_needed` is the question; `note` is the acknowledgement.

Three properties that are the point of it, and are easy to undo:

- **This device's own file is excluded.**
  Our appends are already in the resident log, so replaying for them is waste — and it *races*: `publish_replayed` refuses to publish a tree missing a local op and retries, so a steadily typing user could keep a reload spinning against their own keystrokes.
- **`Watermark` is opaque, and the only way to call `note`.**
  The state recorded has to be the one sampled *before* the read. A reload takes hundreds of milliseconds, a peer can append inside that window, and noting the later sample would record ops as seen that nothing replayed — the one way this guard could **hide** an edit rather than merely delay one.
- **A wrong answer costs latency in one direction only.**
  A fingerprint read from disk cannot call a file that grew "unchanged", so an arriving op is never hidden; at worst a reload is skipped and the next tick takes it. An unreadable directory answers "changed", so the guard degrades to the behaviour it replaced.

The frontend comment that made the poll unconditional is still true and still the reason this is not a frontend fix: relying on the `workspace-ready` event alone *"left the ops on disk without re-rendering — the symptom was 'only shows after I hit sync'"*.
The poll still asks on every tick. Asking is now what is cheap.

## A reload publishes only what it cannot have dropped

The replay runs on a blocking pool thread — a synchronous one holds the Tauri IPC thread through an O(all ops) rebuild and, on iOS, trips the scene-update watchdog.
It therefore runs **outside** the workspace mutex, and that is a window: a local edit can be applied (and appended to `ops-<actor>.jsonl`) after `JsonlStorage::open` scanned the log and before the fresh workspace is swapped in.
The op survives on disk and disappears from the published tree — and the next projection renders that tree over the page's `.md`.
Invariant 8's guard does not catch it: the sidecar still lists the block, so every line on disk reads as "known to the log".
A dropped op becomes deleted text.

The fix is the *publish*, not a longer lock (holding the mutex across the replay reinstates the stall the offload exists to remove).
`publish_replayed` reads `workspace.log().len()` under the lock before the replay and compares it under the lock at swap time, **in the same critical section as the swap** — splitting the two, which is what both clients did, reopens the window on a smaller scale.
The marker is exact for the question: `Workspace::apply` appends to the resident log exactly when it also persists, the log is never pruned (`apply_lru_cap` bounds the op *cache*), and a `WorkspaceBatch` cannot outlive the critical section that reads it.
Peer ops are deliberately not covered — sync ingest never touches the live workspace, so a replay that misses one is no worse than the tree already on screen.

A lost race retries (`RELOAD_ATTEMPTS`, bounded so a continuously-typing user cannot hold a reload in a loop); exhausting it **refuses** and leaves the workspace untouched rather than publishing a lossy tree.
Both clients call `reload_workspace_into`; `tests/reload_race.rs` pins the behaviour and pins that neither client replays on its own.

## A page that stopped syncing

Every open path (`open_today_journal`, `open_journal_for`, `open_page_by_slug`, `open_ref`) refreshes the page's `.md` from the tree before reading a view off it (issue #166).
That refresh can be **refused**: root `CLAUDE.md` invariant 8 forbids overwriting a `.md` holding content that exists in no op, so `apply_page_md_with_sidecar_if_stale` returns `ActionError::PageMarkdownAheadOfLog`.

The refusal is correct and it freezes the page in *both* directions — those lines never reach another device, and a peer's edits never reach this `.md` — until `outl reconcile --ahead-of-log` runs.
It used to die in a `tracing::warn!`, so the user saw a page that had silently stopped updating with nothing on screen to say why, and on iOS no binary to fix it with.

`helpers::reproject_stale_md` is where a GUI open path asks, and the verdict itself is `outl_actions::ProjectionRefusal`.
It moved down in [#292](https://github.com/outlmd/outl/issues/292): the TUI needs the same classification on its own open path and cannot depend on this crate, so the client with the hardest failure mode had no verdict at all and opened a frozen page silently.
What is left here is the DTO and the log line:

- `ActionError::PageMarkdownAheadOfLog` → `ReprojectOutcome.ahead_of_log`, which the open command hangs on `PageView.md_ahead_of_log` (via `PageView::with_ahead_of_log_check`, which also sets `md_ahead_of_log_checked` so the clients know this reply is authoritative and can clear a banner the reconcile fixed) and `@outl/shared`'s `<PageAheadOfLogBanner />` renders.
  The copy — including the fact that a mobile user has to go to a computer — lives in `@outl/shared/warnings::aheadOfLogNotice`, one owner for both clients and now a **declared mirror** of `outl_actions::refusal::ahead_of_log_notice`, which every Rust surface reads.
  The headline and the command are pinned across the boundary by `outl_actions::refusal::tests::the_shared_frontend_copy_says_the_same_thing`; the banner's extra fields have no terminal equivalent and are deliberately not mirrored.
- everything else → `ReprojectOutcome.other_error`, a local retryable condition.
  Only `open_ref` surfaces it, through its existing `ref-projection-failed` event; a disappearing toast is the wrong surface for a page that stays broken until a command runs.

**The open must never fail because of this.**
The guard withheld a *write*; the `.md` on disk is still readable, so the page opens showing exactly what is on disk.
Turning the refusal into an `Err` would trade a stale page for no page at all on the hottest path in the app.
`tests/ahead_of_log_view.rs` pins all three properties (the notice reaches the reply, the page still opens with its content, a healthy page stays quiet).

**Closed in the same change that opened this note.** A local mutation used to overwrite those lines: `finish_in_page_with` queued an unconditional `apply_page_md_with_sidecar` on the `ProjectionWriter`, so the write the read path refuses happened on the next keystroke commit. Every GUI write path now routes through `outl_actions::apply_page_md_with_sidecar_guarded` (`projection.rs`, `commands/block.rs`, `commands/template.rs`), which asks the one question that matters and skips the projection instead of deleting. The user's edit is never at risk either way — it went through `Workspace::apply`.
Post-mutation projection failures never turn that durable edit into an `Err`: synchronous paths annotate the successful `PageView` (`md_ahead_of_log` or `projection_error`), and the worker emits `projection-write-failed` with `ProjectionWriteFailed` after an async refusal.
Both clients route the structured refusal to the sticky banner and preserve unrelated failures on their existing status/toast surface.

## A paste rewrites the block being edited

`paste_markdown_at` / `paste_plain_at` are the only mutations that
rewrite the block the user is **currently typing in**, so they return
`PasteReply` rather than a bare `PageView`: `view`, plus the host
block's new `host_text` and the `host_caret` inside it (a **codepoint**
offset, like the `caret` argument).

Both GUI clients hold the block being edited as a draft seeded once, so
a reply carrying only the view left the editor on the pre-paste string —
which the next Esc / blur committed straight back over the paste. The
pasted link vanished from the block and from the `.md`, silently
([issue #488](https://github.com/outlmd/outl/issues/488)).

Two rules:

- **Neither field is computed here.** `outl_actions::PasteOutcome` built
  the string, and `commands::paste::paste_reply` only maps it — one
  function for every paste command, because a second copy is how one of
  them starts forgetting to carry the caret.
- **The caret is not "the end of the host text".** A plain splice leaves
  the user's tail to the right of it. `@outl/shared/paste`'s
  `pasteEditorUpdate` is the clients' one reader.

`commands/paste.rs` also owns the view-mode `paste_block_after(page_id, after_id?, parent_id?, text)`.
Its anchor is resolved **once, inside the commit, before any op**: a `parent_id` live on the page (the zoom root), else an `after_id` live on the page, else the page itself, else `NotInTree` with nothing written.
`create_backlink_sibling(page_id, id, side, row_depth)` is a misnomer kept for the wire: it routes through `outl_actions::create_from_backlink_row`, so `o` on a citing row (`row_depth` 0) makes a first child and the rest are siblings.
`page_backlinks` reads the generation (op-log length, last timestamp), then waits on `ProjectionWriter::barrier()` for every `.md` queued before it, then builds; it caches the build only if the generation did not move, and otherwise serves it uncached.
Both halves are needed: the commit queues its projection and replies before the write lands, so without the barrier the client's immediate refetch read the old `.md`, and the generation check alone let that stale index be cached because no op moved during the build.
`ProjectionBarrier` is not `flush()`: it acks without consuming `failure_since_flush`, which belongs to undo, and an ack-only batch never asks the storage root (`tests/backlink_create_first_child.rs`).
"Live on the page" is `backlink_edit::row_is_live_on`, promoted rather than copied, because a client captures both ids before awaiting the OS clipboard and a peer can trash or move either in between.
`tests/paste_block_anchor.rs` pins each rung, the `new_id` landing and the zero-op refusal.

## One command surface, not two

The bodies always lived here. The **wrappers** did not: each client
hand-wrote its own `#[tauri::command]` shim per command, 3,033 lines
across the two of them to register 72 functions.

The boilerplate was not the problem. The divergence was, and it arrived
by omission: `commands/asset.rs` and `commands/theme.rs` were
byte-identical between the clients, while `commands/history.rs` was 183
lines on the desktop and 22 on mobile, and `commands/exec.rs` was 3
commands against 1. Nobody decided mobile should lack `page_timeline`,
`run_auto_run_blocks`, `resolve_embeds`, `set_page_property`,
`list_shortcut_bindings` or `list_action_support` — the wrappers were
never typed, and nothing could fail. Root `CLAUDE.md` invariant 12 makes
a missing *action* a compile error, but `outl_shortcuts::capability_support`
cannot see a *command* that was never registered: an unregistered command
leaves no trace in any exhaustive `match`.

So the list lives in [`wrappers/catalog.rs`](src/wrappers/catalog.rs),
once, and:

- **A client takes a whole `*_commands!` module or none of it.**
  Registering a command whose frontend does not call it yet costs a
  symbol; not registering it costs a feature that silently does not
  exist on that client.
- **A gap is allowed — it just has to be written down.**
  `tests/command_parity.rs` walks both clients' `commands/` directories
  and fails when either skips a module, unless the pair is listed in that
  test's `DECLARED_GAPS` with a reason. The table is empty today.
- **Registering the backend command is not shipping the feature.**
  Mobile registered `page_timeline` before it had a timeline UI, and the
  mobile column stayed `Missing` until `HistorySheet.tsx` shipped (now `Full`). The catalog
  answers "what can the user do here", not "what does the IPC accept".

Anything that needs more from Tauri than `State<'_, AppState>` — an
`AppHandle` to emit an event, a second `State` for the plugin thread — is
not boilerplate and is **not** generated: `open_ref`, `outl_sync_now`,
`deliver_due_reminders`, the pairing commands and the whole `plugin`
module stay hand-written in the client, where the extra dependency is
visible.

A shared body takes `String`, never `&str`, even when it only reads it.
Tauri hands the wrapper an owned value, so a borrowed parameter buys
nothing and puts an `&` in every generated call site.

## The commit pipeline lives in `outl-actions`

`finish_in_page_with` is still the tail every mutating command calls, but
the *sequence* it runs is now `outl_actions::commit::commit_page`:

1. snapshot the pre-mutation `.md` (only when the host has undo stacks,
   and only kept when the render actually changed);
2. run the mutation — the only step that can fail the commit;
3. drop the cached backlinks index;
4. announce the new ops to peers;
5. project `.md` + sidecar (queued off-thread, or inline).

What stayed here is the Tauri half: `TauriCommitHooks` implements
`outl_actions::CommitHooks` against `AppHost`, and `finish_in_page_with`
builds the `PageView` afterwards. The pipeline moved down because it was
unreachable from the TUI and the CLI — both hold a plain `Workspace`,
neither can satisfy a trait that wants `&Mutex<Option<Workspace>>` — so
each re-derived the parts it thought applied ([#264](https://github.com/outlmd/outl/issues/264)).

`AppHost` deliberately **did not** move. It is shaped by Tauri's managed
state (`Mutex<Option<Workspace>>`, `Arc<RuntimeRegistry>`), and relocating
it would drag `parking_lot` and the lock shape into the UI-agnostic crate
— relocating the problem instead of removing it, which is the question
root `CLAUDE.md` invariant 9 exists to ask. The lock stays in the client;
the sequence moved.

## A link that proposes a block

An `outl://daily/…?append=…&key=…` link proposes a block and the user decides ([`docs/deep-links.md`](../../docs/deep-links.md#adding-a-block-to-a-day-append) owns the contract).
`outl_actions::deep_link_payload` parks the parsed proposal in the host's `PendingLinkAppend`, reached through `AppHost::pending_link_append()`, and emits `{kind:"daily-append", nonce}`.
The default is `None`, which makes all three commands refuse, so a host that does not wire the slot can never write from a link; both clients hold one in `AppState`, a per-process value and never a global.

- **`deep_link_append_status(nonce)`** writes nothing.
  It answers `pending {nonce, date, source, markdown}` (ask), `existing {slug, block_id}` (navigate) or `trashed {date}` (say it was deleted).
- **`deep_link_append_confirm(nonce)`** takes the slot **before** it writes, so a double tap cannot write twice, then commits through `finish_in_page_with` like any page mutation and returns `{view, block_id}`.
  The journal's id is derived from its slug, so the commit knows the page before `append_to_daily` creates it (the `open_with` trick).
  A key that landed on another page between the question and the answer returns that page's view.
- **`deep_link_append_cancel(nonce)`** drops the proposal and writes nothing.

**No command here accepts content.**
That is the whole security argument: the webview holds a nonce, so a confused or compromised frontend can only confirm the proposal the OS delivered, never hand this module markdown of its own.
Adding a parameter that carries text to any of the three is the thing to refuse in review.

`link_append_commands!` is registered by both clients and `tests/command_parity.rs` fails if one skips it.
`@outl/shared/api/link-append` holds the wire types and the wrappers; `@outl/shared/api/link-append-flow` holds `linkAppendCopy` (the confirmation's wording, one owner) and `runLinkAppend`, the one flow both clients call (not a mirror file, so its client-only interfaces need no pin).
`tests/link_append_command.rs` runs the three commands against a real workspace.

## A link that needs fetching

A read-later capture (`kind: read-later`) is a link the host has to fetch before a plugin sees it, and a fetch is up to 60 s of network.
The drain is a command that holds the workspace lock per capture, so it hands the link to `read_later::ReadLaterJobs` and returns.

- **The drain never blocks.**
  `verdict_for` answers from a table and a cache, `Keep` for a link still being fetched, and the file counts in `skipped`.
  The fetch runs on a worker started through `FirstPaintGate::on_open` (a spawn, not the work), never on the command thread and never under the workspace lock.
- **Delete only after `Handled` or `Fallback`.**
  The worker deletes nothing: it parks a verdict, and the next drain acts on it.
  `Handled` deletes the file and lands no line, `Fallback` lands the `text` line through the ordinary path and then deletes.
  Anything else (a plugin thread that is gone, no workspace yet, a panic) removes the job's own entry and leaves the file, so the next drain retries and nothing is lost.
  A consumed verdict stays in the table until its file is gone, so a delete that failed re-answers instead of fetching and delivering again, and drains hold `serialize_drain` so a drain that listed the inbox before another deleted a file cannot start a second job for it.
- **Bridge checks belong to `PluginHost::run_bridge_command`.**
  Which commands a page view may run, the args size cap and the JSON-object rule live in `outl-plugins`; `commands::plugin::page_command` and the two client wrappers add none and remove none.
  A second copy of any of them here is a bridge a client can widen.
- **A handled link is counted in `landed`, and drops the backlink index.**
  The plugin wrote on the worker, where there is no host to invalidate through, so the drain does it when it consumes the verdict.
- **A link that keeps failing becomes its line.**
  The worker counts a failed or panicked delivery in `<ULID>.attempts` beside the capture (`outl_actions::capture::record_read_later_attempt`, not for `workspace_loading`), and `verdict_for` answers `Fallback` at `MAX_READ_LATER_ATTEMPTS` (3).
  The count lives on disk so a restart does not reset it, and `remove_capture` deletes it with the capture.
  Guard: `three_failed_deliveries_turn_the_link_into_its_line`, `the_attempt_count_survives_a_restart`.
- **A `Fallback` removes the article `prepare` stored, unless something holds it.**
  `run_read_later` answers `Delivery { verdict, asset_in_use }`, asking `outl_actions::asset::is_asset_referenced` under the workspace lock it already holds (one pass, once per declined capture).
  The worker deletes `assets/<hash>.md` only when `asset_in_use` is false and no other running job noted the same asset in the table.
  A failed delivery keeps its asset, and two declines racing can both keep it: an orphan, never a loss.
- **`run_read_later` re-projects the run's touched pages, whatever the verdict.**
  A hook with one applied write and one refused answers `Fallback` with the write in the log, so the check is `PluginRun::touched_pages`, not `Handled`.
  Guard: `a_partial_write_that_falls_back_is_still_reprojected` (here) and `a_partial_write_falls_back_and_still_grows_the_log` (`outl-plugins`).
- **No handler means the drain as it was.**
  A host without `AppHost::read_later()`, or a handler cache that says `false`, answers `Fallback` in the same drain.
  The cache is `None` until the plugin host's first load, and `None` is *not* `false`: the drain queues, and the worker finds out.

Guarded by `tests/capture_read_later.rs` (the drain returns while a fetch is held, a file survives a failed or panicking worker, a vanished file's verdict is forgotten) and `tests/plugin_page_view.rs` (the thread's lookup, the bridge refusing what the host refuses, the cache before and after a load).
The two new wire shapes, `PluginPageViewDto` and `PluginPageCommandReply`, are pinned in `tests/wire_plugins.rs`.

## A plugin run never holds the workspace

A plugin run takes seconds (it waits on the network), and the desktop used to freeze for about 2.5 minutes on one click: `plugin_run` was a sync command on the main thread, the plugin thread held the workspace lock across the JS and the HTTP, and the re-projection rewrote all 6,638 pages.
`plugin_thread/runs.rs` is the fix, and it is one shape for every run (`run_command`, `run_sync_hooks`, `run_bridge_command`, `run_read_later`, `page_view`):

1. **Snapshot** under the lock (`TurnSnapshot::capture`, or `PluginHost::snapshot_hooks` / `snapshot_page_view`), then release it.
2. **Run** the JS with no lock. The user keeps typing, other commands keep answering.
3. **Apply** under the lock (`apply_turn`). The host skips an intent whose target the user changed meanwhile and says so in `errors`; the rest land in one batch.
4. **Re-project** `run.touched_pages` only, **one lock per page** (`outl_actions::apply_pages_md`, the guarded writer), so a keystroke waits for one page and never for the pass. A page no longer live is skipped, never rewritten; the pass stops if the root changed. The reply goes out after that.

- **A run applies only to the workspace it snapshotted.** `Workspace::root` is the identity: if it differs at apply, or the slot is empty, the run is abandoned (`PluginHost::abandon_turn`), nothing is written and the reply is an error. A peer reload (`publish_replayed`) keeps the root and does **not** abandon. The root is read off the workspace, never off the storage-root slot: `set_workspace` publishes the workspace before the root slot, so the slot can lag by a step. Both clients' open paths (`workspace_open::boot`, `SyncEngine::reload_workspace`) set it.
- **`ensure_loaded` holds the lock twice, briefly:** once to ask whether a workspace is open at this root, once for `mark_synced`. Reading manifests and bundles and running each plugin's top level happen with no lock.
- **Undo is recorded after the run, and only if it is still true.** The apply slice renders the on-screen page (`page_id` rides the request) right before and right after the apply and hands both back in `PluginRunDto::undo`. The command body (`commands::plugin`) takes the workspace lock, and only if the page still renders to that `after` does it take `history` (order workspace, history) and record `before`. A user edit after the apply means nothing is recorded; a `before` taken at the start of the run, older than a user edit, is never recorded.
- **The commands are async.** `plugin_run`, `plugin_page_command`, `plugin_sync_hooks`, `plugin_config_set`, `plugin_secret_set`, `plugin_secret_remove` and `plugin_settings_describe` run on the blocking pool (`offload::run`), because each waits on the plugin thread, the keychain or the workspace lock. `ReplyHost` clones out of the borrowed `AppHost` what the job needs, which is why `AppHost::history_arc` exists next to `history`.
- **The wire did not change.** Same parameter names, same reply shapes.

Guarded by `tests/plugin_nonblocking.rs` (a loopback server holds the response: another thread locks the workspace and edits within a bound, the edit survives and reaches `onOp`, a swap mid-run applies nothing, a reload mid-run still applies) and `tests/plugin_touched_pages.rs` (untouched pages are not written, a trashed page is not resurrected, the undo step is one step and never predates a user edit). The reprojection's own rules are in `plugin_thread/runs/tests.rs`, and "nothing recorded after a user edit" is `history_external::tests::nothing_is_recorded_when_the_user_edited_after_the_apply`.

## No caller waits forever

Every `PluginService` call goes through `ask` (`plugin_service/wait.rs`), never a bare `recv()`. The caller looks at the thread every `WaitPolicy::poll` while it waits and tells two things apart:

- **Busy**: a plugin turn is running inside its budget. After `quick` (menus, page views, hook sweeps: 2 s) or `run` (commands, install, reload: 5 s) the caller gets a message naming the running plugin, and the request is cancelled through its `Gate`. The thread claims the gate only after the lazy load (which can run a bootstrap), so a request whose caller left is skipped, never run late. `Wait::Patient` (read-later's `has_read_later_handler`, a worker thread whose wrong `false` would be remembered) never gives up on busy.
- **Stuck**: the turn running NOW (published by `outl_plugins::watch::TurnWatch` from the engine seam, so it knows the plugin and its own budget) is past budget + `slack` (`limits::STUCK_SLACK`), or, with no turn running, the request the thread took has made no progress for its kind's budget + slack (`judge`, a pure function). Every call is answered at once and its request cancelled. It is derived from the clock, not stored: the thread works again when the turn ends.

Calls that return a list or an outcome and have nowhere to show an error return the empty value and log the reason (`Unanswered::or_default`); calls that return `Result<_, String>` return the message. `PluginService::spawn_limited` takes `PluginLimits` so a test shrinks the budgets and waits. Guarded by `tests/plugin_wait.rs` and the unit tests in `plugin_service/wait.rs`.

## Background plugin runs

The plugin thread also runs what a manifest declares: `contributes.bootstrap` once after every fresh host load, and `contributes.timers` when `PluginHost::due_timers(now)` returns them ([RFC 0753](../../docs/rfcs/0753-plugin-timers-and-bootstrap.md)).
The loop waits on its channel with `recv_timeout(min(next_timer_due, 15 s))`, not on a ticker thread, because `PluginHost` is `!Send` and a ticker could only enqueue.

- **Quiet.** A background run never toasts and never returns an error to a caller. It logs with `tracing`, and the `PluginRunNotifier` fires **only when the run applied ops**. Both clients build it with `app_run_notifier`, which drops the backlink index and emits the client's event: `workspace-reconciled` on the desktop, `plugin-ran` on mobile.
- **Gate.** `timers_may_run` is the one answer to "may a timer run now": the root is loaded, the client is in the foreground and the workspace slot holds a workspace. The same predicate bounds the wait, so an overdue timer on a backgrounded thread sleeps 15 s instead of spinning.
- **Foreground.** `PluginService::set_foreground(false)` stops timers (mobile has no background ticks). `set_foreground(true)` from false wakes the thread, which evaluates once, so any number of missed intervals is one run.
- **Clock.** `PluginClock` is injectable so a test advances time without sleeping.

Guarded by `tests/plugin_timers.rs`: `bootstrap_runs_once_after_load_and_notifies`, `reload_runs_bootstrap_once_and_timer_one_interval_later`, `bootstrap_failure_does_not_block_other_plugins`, `due_timer_runs_and_collapses_missed_ticks`, `a_run_that_changed_nothing_does_not_notify`, `timer_skipped_while_backgrounded_then_runs_once_on_resume`, `timer_waits_for_the_workspace_instead_of_failing_and_rescheduling`, `backgrounded_thread_with_overdue_timer_does_not_spin`.

## What this crate does NOT own

- The `AppState` structs (fields differ per client) — each client implements `AppHost` on its own state.
- `#[tauri::command]` fns — Tauri's `generate_handler!` needs concrete fns in the app crate, so each client registers 1–3 line wrappers that delegate here.
  **The body always lives here; the wrapper never grows logic.**
- Client-specific surface: desktop `settings.rs` / `fs_watcher.rs`; mobile `bg_sync.rs` / `workspace_picker.rs`.
  Undo-history invalidation across a peer reload (`helpers::invalidate_changed_history`) moved here in RFC 0254 phase 1 — both clients now record snapshots, so both call it from their own `reload_workspace`.
- Business logic.
  Everything that mutates the workspace shape delegates to `outl-actions` — same hard rule as the client crates.

## Rules

- **Both clients register `boot_commands!`, and here that is not a convenience.**
  A client without `boot_mark` never reports a painted frame, so its deferred boot work waits out the gate's whole deadline on every launch instead of starting when the journal appears.
  It still works, which is what the deadline is for; it is just slower, with nothing on screen to say so.
- Adding a Tauri command that both clients need: body here (generic over `AppHost`), one line in the matching `*_commands!` list in `wrappers/catalog.rs`, and an `invoke_handler!` entry in **both** clients.
  Do not hand-write a wrapper — a command registered in only one client is drift, and `tests/command_parity.rs` exists to make that drift fail rather than ship.
- A client that wires `AppHost::backlink_index()` must call `commit::invalidate_backlink_index` after **every** path that can change what a page's backlinks are.
  That's local mutation (`finish_in_page*` already does this), a peer/workspace reload (`reload_workspace`, desktop's `set_workspace`), and a plugin run that applied ops (`commands/plugin.rs::run` / `sync_hooks`, guarded on `applied > 0`).
  Missing one of these serves stale backlinks until the next unrelated invalidation happens to fire.
- **Lock order is `workspace` → everything else.**
  The workspace `Mutex` is the outermost lock; the backlinks index, the undo `history` map and the desktop's `storage_root` slot are only ever taken *inside* it (or on their own).
  `finish_in_page_with` holds the workspace lock for a whole commit and drops the cached index from in there, so any thread that takes the index first and then waits on the workspace is an ABBA deadlock — `parking_lot::Mutex` has no timeout, so the app freezes until the user force-quits it.
  `compute_backlinks_offloaded` did exactly that and pasting was the reliable way in: a paste commits twice (draft flush + the paste) and every commit refreshes the panel, so the two collided within a keystroke.
  Pinned by `tests/backlinks_commit_deadlock.rs`, which stress-runs both paths against a watchdog — a re-inverted order fails the test instead of hanging the app.
- **Do not ask a command for an expensive field nobody is rendering.**
  `peer_status(with_pending)` is the worked example, and the third half of a fix whose first two halves are recorded on that command's own doc comment.
  Moving it to the blocking pool stopped the iOS watchdog killing the app; making the read cheap was `outl-sync-iroh`'s side.
  Neither noticed that `pending_ops` is the only field here that reads the op log, that `pendingLabel` renders it in exactly one place (the Sync panel's device list), and that the always-visible status dot — which reads `online` alone — polls this every 8 s **and** once per `peer-ops-changed`.
  So during an active sync the dot re-counted every op in the workspace several times a second for a number that was not on screen.
  `pending_ops` comes back `None` for a caller that did not ask, which is what it already means before a peer's first exchange, so no renderer needed changing.
  The general rule is root [`CLAUDE.md`](../../CLAUDE.md#critical-invariants-never-violate) invariant 15; [`docs/performance.md`](../../docs/performance.md) has the numbers.
- **The reply a mutation returns is on the hot path too, and `tests/backlink_commit_cost.rs` is the census that says how often it runs.**
  `build_page_view_from_tree` is two lines over `outl_actions::project_outline`, which read the workspace-wide property map once per block: **2,588 ms** to build the reply for one 688-block page, on every mutation, on both clients.
  Reported as "saving a backlink edit is slow", and the cross-page path was not the cause — `edit_block` on the same page cost the same, and the four extra `.md` touches a cross-page commit pays sum to ~85 ms.
  The fix was `outl_actions::tree::group_properties_of`, in that crate; what is left here is the count.
  A cross-page commit walks its page five times (the pre-check, the undo snapshot and its comparison, the inline projection `PatchPage` forces, the reply) and no signature says so, which is why the census is a test with a declared reason per call.
  [`docs/performance.md`](../../docs/performance.md) has the table and the procedure.
- **A command body that is not O(1) is `async`.**
  Not O(1) means it builds a `WorkspaceIndex`, walks the op log, renders markdown, copies files, runs a user's code, or holds the workspace mutex for more than a lookup.
  `offload.rs` owns the mechanics and the crashes that bought the rule, including the one set that *cannot* move off the IPC thread yet (the mutations behind `finish_in_page*`) and why.
- **Hold the workspace lock for the lookup, and nothing else.**
  A synchronous `#[tauri::command]` runs on the IPC thread (only `async fn` entries in `wrappers/catalog.rs` get the threadpool), so the window accepts no keystrokes for as long as anything holds that lock.
  `compute_backlinks_offloaded` takes it for `for_page_split` and the fetch of each direct hit's `Arc` subtree (`BacklinkIndex::subtree`, a refcount bump, part of the lookup); the deep copy of those subtrees (`Backlink::with_children`), the sorts, the `O(hits)` shallow projection of the namespace hits and the `O(pages)` namespace walk run in `shape_reply`, after both locks drop (`tests/backlinks_reply_children.rs` pins it, with a call-site census).
  Folding them back into the locked region is invisible in a test and shows up as a window that stops taking input while a section loads ([`UX.md` → Never block a keystroke](../../UX.md#2-never-block-a-keystroke)).
- Never change a DTO shape without checking the TS side — the frontends depend on the wire format, and the mirror is hand-written on purpose.
  Three test binaries make that safe, and a change belongs in whichever one matches its shape.
  `tests/wire_types.rs` pins a struct's key set.
  `tests/wire_enums.rs` pins an enum's **variant** set, plus each tagged variant's fields.
  `tests/wire_mirrors.rs` pins mirrors declared outside `@outl/shared/api/types.ts`.
  The comparisons live once in `tests/wire_pin/`, the TypeScript reader in `tests/ts_parser/`.
- Client identity (the `CLIENT` str + capability set) stays in each client's `plugin_service.rs` shim, never here.

## The wire mirror is hand-written, so the pin is the safety

Two gaps are worth remembering, because both were invisible in the same way.
Neither was a hard problem — they were a reader that never looked.

**An enum could not be pinned at all.**
`wire_keys` panics on anything that is not a JSON object, and a `serde` enum is a string.
So twelve enums had zero coverage.
`outl_md::ParseWarningKind` shipped **one of its six variants** to TypeScript while the comment above that union claimed variants "land here in lockstep".
A `serde` attribute is never assumed: every pin serializes a real value, so `rename_all`, `rename`, `tag` and `content` are accounted for by construction.
Exhaustiveness is the other half.
`wire_pin::wire_variants!` generates a `match`, so a variant added in Rust stops the pin file compiling, in the one place that also names the TypeScript union.

**The coverage gate walked one file.**
It reported 26 of 34 declarations pinned and the rest exempted, which was true of a universe it had chosen and silent about fourteen mirrors in three other files.
`ts_parser::MIRROR_FILES` is the list now, and the gate prints the intersection of *declared* and *pinned*, not its own call count.
A gate that overstates its reach is worse than no gate: the number it prints is what stops the next person from looking.

Two consequences for anything new:

- **A `serde_json::json!` event payload cannot be pinned**, because there is nothing to serialize.
  `ref-projection-failed` used to be one and is now `state::RefProjectionFailed`, with identical JSON.
  The deep-link payload still is one — built by `outl_actions::deep_link_payload` with `json!`, out of this crate's reach — and `wire_coverage.rs`'s `UNTYPED_EVENTS` records that rather than letting it stay quiet.
- **A hand-written tag needs the real producer.**
  `TimelineEventDto.change`, `ThemeConfigDto.mode` and `SupportDto.kind` are `String`s a match writes, so `commands::timeline::to_dto` and `commands::theme::theme_config_dto` are `pub`.
  A table retyped in a test is a second owner of the fact, which is the thing being prevented.

### Journal stream commands

`commands/journal_stream.rs` is read-only on purpose (no `view_in`, no `reproject_stale_md`, no created day).
`stream_days_in` takes page properties from `project_outlines_with_page_props`, one lock and one property pass per batch, and `order` as a parameter so config is read once.
Both GUI clients use the commands, and the capability is Full on both.

## Pausing, resuming and the startup notice

`PluginLimits::health` is the device's `HealthStore`; the desktop and mobile spawn passes one opened under `app_data_dir/plugin-health` (`plugin_limits` in each `plugin_service.rs`), tests and `PluginLimits::default()` get an in-memory one. `plugin_thread.rs` sets it on every host (`HostFactory::build`), calls `startup_scan` once before the first load, and after the first fresh load sends `take_notices()` through the run notifier as errors only. `app_run_notifier` emits any run with a notification or an error as `plugin-notice` (`plugin_service/notice.rs`; desktop `lib/plugin-notices.ts`, mobile `listenForPluginNotice`), then re-reads only when `applied > 0`.

`PluginService::resume(id)` lifts the pause and reloads (and puts the pause back when the reload is not answered: busy or stuck), `shutdown()` clears the turn markers (desktop `RunEvent::Exit`), and `set_foreground(false/true)` suspends and unsuspends them (mobile background). Registry rows carry `paused` (`registry_list`). Guarded by `tests/plugin_health.rs`.
