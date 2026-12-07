# RFC 0683: The backlinks view (filter, order, section folds) converges between devices as an op

| | |
|---|---|
| **Status** | Accepted |
| **Issue** | [#683](https://github.com/outlmd/outl/issues/683), [#685](https://github.com/outlmd/outl/issues/685) |
| **PR** | [#692](https://github.com/outlmd/outl/pull/692) |
| **Date** | 2026-12-06 |
| **Reference doc** | [`client-backlinks.md`](../client-backlinks.md), `crates/outl-actions/CLAUDE.md` → `view_prefs`, [RFC 0169](0169-backlinks.md) |
| **Invariant** | root `CLAUDE.md` invariants 7, 8, 9, 10, 15 |
| **Guarded by** — the renderer never writes it (R1) | `a_list_value_never_renders_and_the_synced_backlinks_view_depends_on_it` (`crates/outl-actions/src/tree/props.rs`) |
| **Guarded by** — `.md` to tree never overwrites it | `a_hand_typed_view_state_line_never_overwrites_the_synced_value` (`crates/outl-md/tests/view_state_keys.rs`); `desync_recovery_skips_view_state_keys` (`crates/outl-actions/src/view_prefs/tests.rs`) |
| **Guarded by** — reads, defaults and write volume | `unset_or_malformed_view_state_reads_as_default`, `view_prefs_reads_scan_nothing`, `an_unchanged_value_appends_no_op`, `an_unset_order_is_written_even_when_it_equals_the_config_default`, `an_empty_filter_removes_the_key` (`crates/outl-actions/src/view_prefs/tests.rs`); `set_section_folded_writes_once_and_returns_the_stored_folds` (`crates/outl-tauri-shared/tests/view_prefs_command.rs`) |
| **Guarded by** — hidden, refused, not copied | `root_view_state_never_renders_or_suggests`, `view_state_keys_are_hidden_refused_and_never_copied` (`crates/outl-actions/src/view_prefs/tests.rs`); `cli_refuses_and_hides_view_state_keys` (`crates/outl-cli/tests/view_state_keys.rs`); `doctor_does_not_flag_root_or_trash_as_unmaterialized` (`crates/outl-cli/src/cmd/doctor/tests/unmaterialized.rs`) |
| **Guarded by** — convergence and routing | `concurrent_filter_writes_converge_to_the_larger_hlc`, `order_and_folds_converge_independently`, `root_view_state_routes_global_in_a_per_page_workspace` (`crates/outl-actions/src/view_prefs/tests.rs`) |
| **Guarded by** — three-way merge | `a_clause_written_after_the_clients_last_reply_survives_an_unrelated_removal`, `a_stored_clause_for_a_page_this_device_lacks_survives_an_add`, `echoing_the_reply_as_base_and_filter_writes_nothing`, `a_clause_hidden_by_drop_current_page_cannot_be_removed`, `a_removed_clause_is_removed`, `a_polarity_flip_keeps_the_stored_identity`, `an_added_clause_naming_the_current_page_is_refused`, `an_added_clause_matching_a_stored_one_does_not_duplicate` (`crates/outl-actions/src/backlinks_filter/reconcile_tests.rs`); end to end `a_peer_clause_survives_an_unrelated_removal_end_to_end` (`crates/outl-tauri-shared/tests/view_prefs_command.rs`) |
| **Guarded by** — compare-and-set, lock and announce | `filter_cas_reports_stale_and_writes_nothing` (`crates/outl-actions/src/view_prefs/tests.rs`); `a_concurrent_set_rereconciles` (`crates/outl-tauri-shared/src/commands/view_prefs.rs`); `a_set_builds_no_name_table_under_the_workspace_lock`, `a_set_announces_before_the_index_rebuilds` (`crates/outl-tauri-shared/tests/view_prefs_command.rs`) |
| **Guarded by** — open commands, order, peer reload | `open_commands_carry_view_prefs_and_mutations_do_not`, `the_workspace_order_wins_over_config`, `a_peer_root_setprop_reloads_cleanly` (`crates/outl-tauri-shared/tests/view_prefs_command.rs`); `tui_order_comes_from_the_workspace_and_ctrl_o_writes_it`, `tui_picks_up_a_peer_order_after_reload` (`crates/outl-tui/src/actions/nav/backlinks_order_tests.rs`) |
| **Guarded by** — wire mirror | `section_fold_defaults_match_the_owner` (`crates/outl-tauri-shared/tests/wire_mirrors.rs`), plus the `wire_types.rs` and `wire_enums.rs` pins |
| **Guarded by** — clients, folds | `a_reply_asked_before_a_fold_write_never_flips_it_back` (`crates/outl-frontend-shared/src/section-fold/pref.test.ts`); `a_stream_activate_never_reverts_a_fold` (`crates/outl-desktop/src/lib/page-view.test.ts`); `a_peer_fold_lands_the_backlink_cursor_on_the_outline` (`crates/outl-desktop/src/lib/backlinks-fold.test.tsx`) |
| **Guarded by** — phone card | `ten_unchanged_polls_refetch_nothing`, `a_refetch_that_lands_after_navigation_is_dropped`, `a_poll_refetch_waits_for_an_in_flight_removal`, `the_quiet_refetch_keeps_the_toast_and_does_not_buzz` (`crates/outl-mobile/src/components/Journal.backlinks.test.ts`); `chip_classes_use_only_outl_tokens` (`crates/outl-frontend-shared/src/backlink-filter/FilterChips.test.tsx`) |

## Why

PR #692 shipped the backlinks filter, the order and the section folds as per-device state.
The filter lived in `.outl/state/backlink-filters-<actor>.json`, the order in `config.toml`, the folds in `localStorage`.
Set a filter on the desktop, open the phone, and the same page shows every backlink.
Flip the order on the phone and the desktop does not follow.
Fold Backlinks on one machine and the other still shows them.

The user asked for exactly that: the definitions of filter, order and the rest should travel with sync.
The same branch also had two bugs on the old storage.
The order toggle did nothing under `managed = true`, because `outl_config::save` is a no-op there.
The phone applied the per-actor filter file, which is always empty on a phone, so it filtered nothing and said nothing.

PR #692 is unmerged and unreleased, so the per-device storage has no users to migrate.
It is deleted, not migrated.

## What we chose

**The carrier is `Op::SetProp` under five hidden keys.**
No new `Op` variant.
`SetProp` already flows through every decoder, the offset index, the snapshot (`properties`) and LWW by HLC in `apply_op`.

| Key | Anchor | Value |
|---|---|---|
| `outl-backlinks-filter` | the page root | JSON of `BacklinkFilter` |
| `outl-backlinks-order` | `NodeId::root()` | `newest` or `oldest` |
| `outl-section-fold-backlinks` | `NodeId::root()` | `true` or `false` |
| `outl-section-fold-nested-pages` | `NodeId::root()` | `true` or `false` |
| `outl-section-fold-namespace-mentions` | `NodeId::root()` | `true` or `false` |

The user-facing list, with how each value is changed, is [Properties → The backlinks view](../properties.md#the-backlinks-view).

Order and folds are workspace-wide, so they sit on the root.
Root routes `Route::Global` even in a per-page workspace.
They are separate keys so each converges on its own: folding on the phone never clobbers an order changed on the desktop.
This is the first production `SetProp` on `NodeId::root()`.

**Every value is `PropValue::List(vec![Text(s)])`.**
`renderable_prop_value` returns `None` for `List` in every binary since 9a06e322 (v0.13.10), and so do block render, clipboard and the property index.
A `Text` on the root would never be rendered either, but an old binary's property index would still pick it up.
`List` costs the same and closes that too.
One encoder and decoder pair lives in the owner.
Anything else (a bare `Text` an old binary's chip edit wrote, malformed JSON, an unknown facet kind, a list of two) reads as unset and never errors.

**One owner: `outl_actions::view_prefs`.**
It is the only reader and writer of the five keys.
The key strings live in `outl_md::view_state`, because `outl-md/src/diff.rs` and `outl-actions/src/desync.rs` both have to skip them on `.md` to tree, and `outl-md` cannot depend on `outl-actions`.
`PAGE_FRONTMATTER_KEY` is the precedent.
`is_page_model_key` calls `is_view_state_key`, so every renderer, property panel, suggestion list, timeline, merge and template path hides, refuses or does not copy them without a call-site edit.
`key_rejection` gives each key its own sentence naming the real control.

**Writes happen only on an explicit user action.**
No read ever writes.
Nothing that depends on which pages this device holds (pruning, relabel, `drop_current_page`, page-id resolution) is ever written back, because a device lagging on page sync could then delete another device's clause under LWW.
A write is skipped when the value is unchanged, so a click that changes nothing appends no op.
An empty filter is `SetProp(value: None)`, which removes the key.

**The filter write is a three-way merge with a compare-and-set.**
The client sends `base` (the filter it was looking at, in display space) and `filter` (the edited one).
`reconcile_for_write` applies only the difference between `base` and `filter` onto the stored value.
It removes the stored clauses the user removed, adds the ones the user added, flips polarity where the two disagree, and keeps every stored clause `base` does not have, at its position.
So a clause a peer wrote after the client's last reply survives an unrelated removal, and a clause the reply hid with `drop_current_page` cannot be removed.
The function is pure: no `&Workspace`, at most one name table, and it runs with no lock held.
`view_prefs::set_backlinks_filter` then writes under a brief lock only if the stored value still equals what the reconcile saw.
Otherwise it returns `Stale(now)` and the caller reconciles again, at most three rounds.

**Writes bypass `commit_page`.**
These keys change neither the `.md` nor the sidecar.
The write goes straight through `Workspace::apply`, like `set_block_collapsed`, not through `commit_page` (whose default would drop the whole backlinks index on every click).
They are not undoable and not in page history.
Every write announces to peers through `announce_view_state`, right after the write and before the backlinks index rebuild, so the other device does not wait on a cold index.

**Order: the workspace wins, `config.toml` is the default.**
`[display] backlinks_order` stays as the default for a workspace where no device ever set the order.
Every writer (desktop, phone, TUI `Ctrl+O`) writes the workspace key.
Once any device flips the order, the config value is ignored for that workspace and there is no reset.

**Folds are Rust state the clients read.**
`@outl/shared/section-fold` keeps its component API, but its source of truth is the workspace.
The open commands' `PageView` carries `section_folds` and `saved_backlinks_filter`, filled once per open through `PageView::with_view_prefs`.
Mutation replies, stream batches and previews carry `None`, and clients never hydrate from them.
Clients hydrate only where the value can have changed: boot, workspace switch, the reopen after a peer reload, and the `set_section_folded` reply, each behind a ticket that refuses a reply built before a local fold write.
Defaults when unset: Backlinks open, Nested pages open, Mentions folded.

**The phone shows the filter.**
It applies the synced filter, shows the chips and "N of M", and removes a clause with × (44 px target), with an Undo toast that re-sends the previous filter through the same three-way merge.
It cannot add a clause.
The `BacklinkFilter` verdict goes from `Missing` to `Partial`.
The chips component lives in `@outl/shared/backlink-filter`.
The phone does not draw the Backlinks fold, so a synced `outl-section-fold-backlinks = true` is ignored there.
It folds Nested pages and Mentions.

**The TUI reads and writes the order only.**
It re-reads it after a peer reload.
It does not filter and does not fold.

## Why not the alternatives

**A new `Op` variant.**
An old peer drops the line it cannot decode.
Its per-actor `count` then stays short, and `ops_missing_for_capped` re-sends that actor's whole log (or a rotating 20k window) on every exchange, forever.
An old build on the same Mac (brew CLI, MCP, `outl serve`) persists an offset index without the new lines, and the new build trusts it.
`SnapshotBody` needs a side table, so `SCHEMA_VERSION` bumps and every device replays the full log once (9.1 s on the desktop, jetsam on iOS at 722k ops).
`SetProp` costs none of that.

**A sidecar or `.outl/state` file.**
That is the design this RFC deletes.
A single shared file is last-write-wins and loses concurrent writes silently, which is what invariant 7 forbids.

**`Text` on the page root.**
An old binary renders `Text` props into the `.md` through `renderable_prop_value`.
A synced filter would land in every page's markdown, including on peers.
`List` renders nothing in every binary since v0.13.10.

**Plain key names (`backlinks-order`, `backlinks-filter`).**
Plain names collide with properties people write by hand or import from Logseq and Obsidian.
The `.md` reader skips a view-state key, so a hand-typed line produced no op, and the next projection removed it from the file with no error and no guard.
The `outl-` prefix keeps the keys outl-owned, and the skip and the refusal apply only on a page root or on `NodeId::root()`, never on an ordinary block.

**A whole-filter write without `base`.**
The client sends its whole screen and the server stores it.
A clause the server already holds (written by a peer after the client's last reply, or hidden by `drop_current_page`) is deleted by an unrelated click.
The old contract had a silent beneficiary: the client that always won by sending everything.

## The opposite direction

**tree to `.md`.**
The five values are `List` and/or on `NodeId::root()`, and `is_page_model_key` hides them, so no renderer writes them.
A test pins this under an unknown key, which is exactly what an old binary does.
The guarantee is load-bearing: if `List` ever gains a render syntax, every stored filter lands in every `.md`, on peers too.
The comment on `renderable_prop_value` now says who depends on it.

**`.md` to tree.**
`outl-md` `diff.rs` and `desync.rs` skip the keys, so a hand-typed `outl-backlinks-filter:: x` line cannot overwrite the synced value.
A view-state write never touches the `.md` or the sidecar and never runs a projection, so it cannot create unlogged content or a hash match without a log entry (invariant 8).

**Read path.**
Nothing on a read path writes.
A malformed or future value reads as default and is never written back.

**What this permits that it did not before.**
`outl doctor` assumed every op target is in `Tree::nodes`.
Root never was a target, so the unmaterialized-op check now exempts root and trash.
`outl block prop list` (and MCP `outl_block_prop_list`) on a page root skips the keys.
`get`, `set` and `delete` are refused by `key_rejection`.
`outl_backlinks` applies neither filter nor order, as before: a UI filter applied silently to an agent would hide rows the caller cannot know are missing.

**Cleanup.**
Superseded ops are never compacted away.
One op per real change, and the no-op skip keeps clicks from adding more.
A trashed page keeps its filter inert in the tree and gets it back if revived under the same id.
A merge never copies it.
The old per-device files are left inert, because nothing reads them.

## How it cannot regress

1. **The invariant.**
   Root `CLAUDE.md` gets a row in "Decisions you don't get to revisit": `outl_actions::view_prefs` is the single owner of the synced backlinks view.
   Invariant 7 already says the state belongs in an `Op`.
2. **The tests.**
   Named in **Guarded by**.
   They cover:
   - a `List` never renders, even under an unknown key
   - a hand-typed `.md` line never overwrites the value
   - every key is hidden, refused and not copied
   - reads scan nothing, and an unchanged value appends no op
   - the three-way merge keeps a peer's clause and cannot remove a hidden one
   - the write is a compare-and-set that re-reconciles on a concurrent set
   - no name table is built under the workspace lock
   - two replicas converge to the larger HLC
   - the Tauri DTOs and the fold defaults are pinned against their TypeScript mirrors

## Scope

**Mixed fleet.**

| New | Old | What happens |
|---|---|---|
| desktop | phone (TestFlight lag) | The phone keeps its `localStorage` folds and the config order, shows no chips, and its order toggle never reaches the desktop. |
| desktop | brew TUI or CLI on the same Mac | Old `Ctrl+O` writes `config.toml`. The new desktop follows it only until the workspace key exists. After that the old toggle looks inert. |
| any | old beta peer over iroh | It decodes `SetProp` fine. Its property panel shows a `outl-backlinks-filter` chip, and its suggestions offer the key. Deleting the chip there clears the filter everywhere. |
| any | stable old build over iroh | Already cut off by the post-quantum `feat!` ([RFC 0653](0653-pq-key-exchange.md)) in the same release window. |

No code can fix an old binary.

**Merge and template on an old binary.**
`outl page merge` and template instantiate on a binary that predates this change copy `outl-backlinks-filter` from the source page to the destination, like any page property.
A new binary then shows an inherited filter.
A clause naming the page itself is hidden by `drop_current_page`.
Nothing reaches a `.md`.

**Per-page shards.**
The page-root filter routes to the page's shard in a per-page workspace, and iroh does not sync those shards today.
That is pre-existing and the layout is opt-in ([#110](https://github.com/outlmd/outl/issues/110)).
Order and folds sit on the root, so they sync in every layout.
There is no code change for it here.

**Concurrent whole edits that never saw each other.**
If both clients' `base` predates the other's write, the clauses both changed are last-write-wins by HLC.
The three-way merge keeps everything else.
The announce and the refetch on peer reload narrow the window.

**Mobile undo.**
It ships.
The phone cannot add a clause, and view-state writes are not undoable anywhere else, so the toast is its only way back from a mistaken ×.

**Not covered.**
The TUI does not filter and does not fold.
The phone does not draw the Backlinks fold.
Per-client verdicts live in `outl_shortcuts::support` and are generated into [`client-parity.md`](../client-parity.md).
