# Performance

outl's premise is that it is instant on a graph nobody else opens.
A 750,000-op workspace with 168,000 blocks has to feel like a text file, on a laptop and on a phone.

That is not a quality bar applied once a feature works.
It is the feature — and it fails in a shape no test catches: every function is reasonable on its own, every assertion passes, and the app cooks.

Root [`CLAUDE.md`](../CLAUDE.md#critical-invariants-never-violate) invariant 15 is the rule.
This page is the incident that bought it, the checklist it generalises to, and how to measure.

Launch specifically has its own page: [`boot-performance.md`](boot-performance.md).

## The incident: a cheap read, asked six times

`outl_sync_iroh::oplog_census` answers *which ops does this device hold*.
It was **already the optimised path**: an earlier round replaced `JsonlStorage::open` + `all_ops` (342 ms, 132 MB) with a read of the op log's offset sidecar (100 ms), after the iOS scene-update watchdog killed the app on launch over it.

That fix cut the constant and left the shape.
The read stayed `O(total ops)`, nothing memoised it, and no caller knew another had just asked the same question.

Counted on the maintainer's workspace — 748,684 ops, 23 actors, 4 peers — **one sync exchange asked for it six times**:

| Call site | When |
|---|---|
| `pending.rs` ← `peer_status` | the desktop dot's 8 s poll, plus once per `peer-ops-changed` |
| `engine_sync.rs` (clock) | once per peer per exchange, initiator |
| `engine_sync.rs` (`ops_missing_for`) | once per peer per exchange |
| `engine_serve.rs` (clock) | once per inbound connection served |
| `engine_serve.rs` (`ops_missing_for`) | once per inbound connection served |
| `oplog.rs` (ingest dedup) | once per received batch, **holding the device-wide append flock** |

On top of that, `ops_missing_for` called `JsonlStorage::open` whenever the selection was non-empty: a full load of **both** index sidecars for every actor, 160 MB resident and 55 ms, to re-derive byte offsets the census already held.

Measured cost per exchange, per peer: **~710 ms of CPU**, to move a number of ops that on a converged device is zero.
The catch-up loop runs it every 8 s against every peer; `MAINTENANCE_RESYNC` re-dials a healthy peer after 10 s.

What the user saw on a real machine (136 samples over 4.5 min of an idle app):

| | |
|---|---|
| p50 CPU | 0.5 % |
| p90 CPU | 30 % |
| peak CPU | **131 %** (more than a full core) |
| RSS | 753-779 MB, with 160 MB spikes per concurrent `open` |

The freeze was not the CPU.
It was those allocation spikes against an already-large process plus 306 MB of op log in the page cache: macOS started compressing memory and the window stopped taking keystrokes.

**No test failed.**
The entire suite was green before, during and after.

## What fixed it

Three changes, in order of how much they bought:

1. **One census per exchange, carrying the offsets.**
   `Census::read` is one pass that answers all three questions an exchange asks — the clock (`vector_clock`), the selection (`ops_missing_for` ranges over the same indexes) and the op bodies (the offsets, spent by `read_ops_at_offsets`).
   The responder shares one census between its clock and its selection, because nothing mutates the log between them.
   The initiator deliberately does **not**: its ingest appends the peer's ops in between, so the step-1 census describes a log that no longer exists.
2. **No `JsonlStorage::open` on the send path.**
   `JsonlStorage::read_ops_at_offsets(ops_dir, &[(actor, ts, offset)])` seeks straight to each op.
   `read_op_at_offset` is the one owner of "seek to an offset the index gave us and parse the op back"; the instance method `read_op_at` is its other caller.
3. **The census stops rebuilding what it just read.**
   One producer per file is the invariant every writer upholds, so the regrouping by `Hlc::actor` is almost always the identity — and taking the loaded `OffsetIndex` whole in that case skips re-inserting 748k HLCs into a second `BTreeMap`.
   That one change was 100 ms → 38 ms; the parallel read across actors on top of it is worth ~10 %, because a single actor holds 68 % of the ops ("the ceiling is one file, not the thread count", as `index_load.rs` already said).

Plus the client half: `peer_status(with_pending)`.
`pending_ops` is the only field that reads the op log, and `pendingLabel` renders it only where a device list is on screen: the desktop's Sync panel and the phone's Devices sheet.
The sheet re-reads it after a pass that moved data, never after an idle one, because the journal's 3 s poll runs an idle pass against every peer.
The always-visible status dot reads `online` alone, so it asks for reachability (an in-memory read of the transport's own dials) and nothing else.

Result, on the same workspace:

| | before | after |
|---|---|---|
| per exchange side | ~221 ms (3 censuses + 1 open) | **39 ms** (1 census, 0 opens) |
| census itself | 100 ms | 38 ms |
| status-dot poll | 100 ms every 8 s + per delivered op | ~0 |
| resident index per exchange | 160 MB | 0 |

## What was rejected, and why

**A memoised census keyed on a per-actor `(len, mtime)` fingerprint.**
The op log is append-only, `Coverage::Grew` already expresses "re-scan the tail", and `outl_tauri_shared::ops_watermark` is the same idea one layer up — so this would have taken the converged case to ~0 instead of 38 ms.

It was not built, for two reasons that are worth keeping:

- **38 ms per exchange is already inside the budget.**
  Two reads per exchange against a peer re-dialled every 10 s is under 1 % of a core.
  Invariant 11's question applies to the fix as well as to the problem: attribute the remaining cost before spending a design on it.
- **A wrong invalidation here is silent non-convergence.**
  A stale census advertises a short clock (the safe direction, since a peer concludes we have a gap and resends) *or* under-sends ops we actually hold, which stalls a direction of sync with a green dot.
  That is the failure mode this crate has paid for twice already.

If it is ever needed, the cache belongs in `outl-sync-iroh`: all six call sites live there, so the owner is single and the scope closed.
It owes invariant 9's four questions, in particular *what cleans it up* — a global keyed by workspace path grows with every `TempDir` a test opens.

## The second incident: an accessor that lied, on the reply every mutation returns

`outl_core::tree::Tree::properties_of` answers *what properties does this block have*.
Its doc comment said it does that "in one pass without scanning the whole property map".
It does the opposite: `self.properties.iter().filter(|((n, _), _)| *n == node)` over the workspace-wide `HashMap<(NodeId, String), PropValue>`.
That sentence is gone: the accessor now states the cost, carries the number, and names the pass a caller walking a subtree wants instead.
Fixing the call sites and leaving the doc would have left the cause armed for the next reader, which is how the second instance arrived in the first place.

Two projections of the same subtree ended up on opposite sides of that.
`render_page_md` collapsed its per-node reads into a single `iter_properties` pass years ago and wrote the measurement down (13.8 ms → 4.4 ms per page).
`project_outline` — the other one, in the same crate, ~200 lines away — kept asking per node.

That is the DTO **every GUI mutation replies with**: `build_page_view_from_tree` is two lines over `project_outline`, and both clients wire a `ProjectionWriter`, so it is the only reply arm either one ships.

Reported as "saving a backlink edit is extremely slow", found by running the real desktop app.
Measured on the maintainer's workspace — 175,096 nodes, 193k properties, 5,257 pages — editing a block whose page holds 688 top-level blocks and 4,670 in the whole subtree:

| | Before | After |
|---|---|---|
| `build_page_view_from_tree` (the reply) | **2,588 ms** | 14 ms |
| `render_page_md`, the same walk through the pass that existed | 10.8 ms | 10.8 ms |
| `edit_backlink_block`, end to end | **2,650 ms** | 110 ms |
| `edit_block` on the same page, end to end | **2,515 ms** | 56-93 ms |

The per-node read, timed on its own over that subtree, is **2,788 ms** — the whole of it.

Three things worth keeping:

- **The reported path was not the guilty one.**
  The cross-page backlink commit was blamed for four `.md` touches; those sum to ~85 ms, and the in-page `edit_block` was equally slow on the same page.
  The asymmetry was only *which page*: an in-page edit lands on today's journal (a dozen blocks), a backlink row lands on whatever hub page the citing block lives on.
  The diagnosis has to survive being measured against the path that is supposedly fine.
- **An accessor's doc comment is not a measurement.**
  Both readers were written by someone who had read that sentence.
- **Cost scales with the whole workspace, not the page.**
  A 13-block journal day paid 31 ms of property scanning for its reply; the number grows with every property anyone adds anywhere, forever.

The fix is `outl_actions::tree::group_properties_of` — one pass, subtree-scoped, with the value mapping as a parameter so the renderer can keep dropping a `PropValue::List` the outline DTO joins.
The ratchet is `outl-actions/tests/outline_property_pass.rs`, which refuses the `properties_of` **ident** — read off the file's token stream, not matched as text — in any file that projects a node from the tree.
It found a third instance while being written: `project_outline_node_shallow`, called per referencing block by `build_backlink_index`.

Its first version was lexical and scored **zero** against the file it exists to refuse, because rustfmt breaks `workspace.tree().properties_of(node)` across three lines; its other assertion was satisfied by a doc comment naming the pass.
That is why the pre-fix `outline.rs` is committed verbatim as a fixture and the ratchet is run against it (`the_ratchet_fires_on_the_projection_it_replaced`).
**A ratchet nobody has pointed at the defect is a ratchet nobody has tested** — the lesson generalises past this file.

**What is still true after it is a different question.**
A cross-page commit walks its page five times: the ahead-of-log pre-check, the undo snapshot, the comparison that decides whether to keep it, the inline projection `BacklinkRefresh::PatchPage` forces, and the reply.
At ~12 ms a render that is ~60 ms of the remaining 110 ms.
The census that pins the number is `outl-tauri-shared/tests/backlink_commit_cost.rs`.

### The synchronous projection, and why it was left

Of those five, the inline projection is the one structural item left: **~45 ms**, on the IPC thread, holding the workspace lock.
It is not a mystery and it is not cheap to take — this is the record so the next person to profile this path does not re-derive it, or take it without knowing the price.

It is feasible.
`BacklinkRefresh::PatchPage` forces an inline write because the backlink patch re-reads the `.md` it just wrote (`reindex_page_from_disk`).
`build_backlink_index`'s `walk_page` already walks the **tree**, so a `reindex_page_from_tree` would remove that reason and let the projection be queued like any other.

It was not taken because the two walks disagree in three ways, and each one changes what a backlink row *is* rather than how fast it arrives:

- **Block id provenance.**
  The from-disk walk takes ids from the sidecar, the tree walk from the node.
  A page whose sidecar is stale or absent indexes under different ids, so a row would point somewhere else.
- **`block_text` todo-stripping.**
  The two builders reach the row's text by different routes, and only one of them splits a `TODO ` prefix the way `split_todo` does.
- **Crumb-frame shape.**
  `backlinks_crumbs::CrumbFrame` borrows already-parsed tokens on the from-disk path and defers the tokenize on the tree path; the trail a row renders is built from whichever it got.

So it is a change to backlink **correctness**, owed its own diff and its own review, not a rider on a perf fix whose dominant term was already 24× down.
`crates/outl-actions/CLAUDE.md` → "A backlink's breadcrumb" and `backlinks_index_disk.rs` are where the two builders' agreement is pinned today; that suite is what a `reindex_page_from_tree` would have to satisfy.

Three smaller items were left for reasons that are **not** this one, recorded so nobody re-opens them as perf work:

- **The reply still comes from the tree** (13.4 ms) rather than from disk (6.6 ms).
  On a writer-wired host the tree is the source of truth, and swapping would couple the reply to the inline write having landed, for 7 ms.
- **Four renders where two would do** (~22 ms).
  Collapsing them means threading a rendered string through `reproject_stale_md` and the invariant-8 write gates.
  Recorded in the census instead.
- **The undo snapshot of a page the user is not looking at** (~22 ms).
  `commit_page` does this for every commit, so invariant 11 applies: the in-page path pays it too and it is not this design's cost.

## A citing block's children, carried by the backlinks index

The "Linked from" panel draws each citing block's subtree (four levels), so the from-disk index now keeps it.
It is a side table of `Arc<[OutlineNode]>` beside each entry, and a lookup still clones a leaf: the deep copy happens once per direct hit after the locks drop.
Cost on the maintainer's graph (3,456 pages, release build, a copy of the `.md` and `.outl` files, `crates/outl-actions/tests/bench_backlinks_subtree.rs`):

| | before | after |
| --- | --- | --- |
| `build_backlink_index_from_disk` | 1.11 s | 1.15 s |
| resident memory after the build | +84 MB | +133 MB (+49 MB) |
| lookup under the workspace lock (`buser`, 853 direct + 3,702 namespaced) | 5.4 ms | 5.4 ms (same code) |
| fetching the 853 subtree `Arc`s, still under the lock | n/a | 62 µs |
| deep copy of 615 subtrees (3,572 nodes), after the locks drop | n/a | 1.2 ms |
| `page_backlinks` payload for `buser` | 753 KB | 2,486 KB |

The build time did not move, because the parse already held the tree and only threw the children away.
The price is memory (+49 MB, about 58% on top of the index) and a payload 3.3x larger for the busiest page.

**What bounds the payload.**
`shape_reply` spends `SUBTREE_NODE_BUDGET` (2,000 nodes) per reply, counting each subtree's nodes before the deep copy and in display order, after the sort.
The first hit whose subtree does not fit closes the budget, so the rows from the top keep their children and every row below ships shallow, exactly as before this feature.
The measured 2,486 KB is about 0.5 KB per subtree node, so the busiest page lands near 1.7 MB (derived from that rate, not re-measured), and a page whose citing blocks have a handful of children each is unaffected.
The panel refetches on every peer reload and cross-page commit, which is why the reply, not the first open, is what is bounded.
What remains: a row past the budget shows no children and no "+N" indicator, because that needs a new wire field (pins in `wire_types.rs`, three clients).
A first hit larger than the whole budget starves the rows below it.
Nothing here is measured on a device, only on the desktop build.

**The old index is freed off the commit path.**
Dropping a `BacklinkIndex` is a free of every small `OutlineNode` and `Arc` allocation in it (the +49 MB above).
`invalidate_backlink_index` and the page merge/rename tail used to do that while the workspace lock was held.
They now take the value out of the slot and drop it on a throwaway thread (`commit::discard_slot`), after the slot's guard is released.

## The page graph, folded out of the same index

The desktop graph view (`graph_snapshot`) reads the warm `BacklinkIndex` slot the backlinks panel holds, through the one helper both commands share (`with_backlink_index`).
It adds no `O(total ops)` read: a cold slot pays the disk build once (about 1.1 s on the 3,456-page graph above) and that build warms the panel too; a warm slot only pays the fold.
The command runs only while the graph is open: the panel's resource is gated on `appState.graphOpen`, so nothing is asked at boot, on a page-list bump or on a peer reload (invariant 15, question 2).

Measured with `cargo test -p outl-actions --release --test bench_backlinks simulate_page_graph -- --ignored --nocapture`, median of 7, on generated workspaces:

| | 620 nodes, 4,525 edges | 2,900 nodes, 28,813 edges |
| --- | --- | --- |
| index build (in memory, for scale only) | 3.99 ms | 22.76 ms |
| `page_graph` fold on a warm index | 0.96 ms | 7.78 ms |
| `neighborhood`, depth 1 | 0.099 ms | 0.477 ms |
| `neighborhood`, depth 3 | 0.185 ms | 0.976 ms |
| JSON serialization | 0.20 ms | 1.20 ms |
| JSON size | 291 KB | 1,815 KB |

**The fold runs under both locks, workspace then index**, because it is the lookup.
So the warm fold time above is also how long a commit can wait while the graph is opening: about 1 ms on the smaller workspace and 8 ms on the larger.
There is no live refresh while the graph is open, so this is paid once per open or per Global / Local / depth change, never per edit.
Not measured on the maintainer's real graph, nor on a device; the generated workspaces are the only numbers so far.

## The backlinks filter, on the busiest page

The filter (issue #685) runs in `shape_reply` on every `page_backlinks` while a page has one, so it is on the path every peer reload and cross-page commit takes.
Cost on the maintainer's graph (3,520 pages, release build, a copy of the `.md` and `.outl` files, `crates/outl-actions/tests/bench_backlinks_filter.rs`), page `buser`, median of 7:

| | time |
| --- | --- |
| empty filter (the branch every page without one takes) | 0 |
| one page include clause (`hit_mentions` + one name table + apply, 854 → 450 hits) | 3.1 ms |
| one text include clause (no name table) | 0.6 ms |
| `backlink_facets` (1,215 candidates; only while the popover is open) | 3.7 ms |

The page clause is the expensive branch because it builds the key → pages table, once per reply and never for a text-only filter (`name_tables_are_built_once_and_only_when_needed`).
Not measured on a device.

## The embed resolver, and the index it rebuilt every time

`resolve_embeds`, `resolve_page_embeds`, `search_blocks`, `list_open_tasks`, `journal_days_with_content` and `copy_block_ref` / `copy_block_embed` each ran `WorkspaceIndex::build`: every `.md` and sidecar read and parsed.
On a real 3,474-page / 94k-block graph that is 805 ms, and one page open could ask for it up to four times to resolve a handful of `((blk-...))` refs (issue [#690](https://github.com/outlmd/outl/issues/690)).
Invariant 15, question 1: the callers asked the same question in the same breath.

They now read one `DiskIndexCache` held by the host (`AppHost::disk_index()`, `outl_tauri_shared::disk_index`).
Each call revalidates it against the page files' fingerprints (len, mtime, inode) and re-reads only what moved: 25-29 ms with nothing changed, against 805 ms for the build.
It is revalidated rather than invalidated, so no commit, reload or peer write has to remember it exists.

Where the cost lives now: the desktop retains the index.
Mobile keeps no slot, because the build peaks at 236 MB RSS on that graph; its commands still build per call.
`run_auto_run_blocks` reads it too, before taking the workspace lock, so a commit made while a page opens does not wait on a workspace-wide read.

Tests: `crates/outl-md/tests/index_cache.rs` pins equivalence against a fresh build and, through `RefreshStats`, that a refresh parses no page when nothing changed and only the edited page after one edit; `crates/outl-tauri-shared/tests/disk_index_shared.rs` pins the host slot.
The numbers above were measured on a real graph, not a fixture.

## The checklist

Before merging anything on a hot path — a sync exchange, a boot phase, a command the frontend polls, a render:

1. **Who else is asking this, in the same breath?**
   Grep the read's callers, not just the one you are writing.
   Six call sites with one answer is one read, passed along.
2. **Is anyone looking at this answer?**
   An expensive column computed behind a closed panel is waste, and a polling loop is where waste multiplies.
   The fix is usually not a faster computation; it is not computing it.
3. **What does it cost at the size a real graph reaches?**
   Not the fixture's nine ops.
   An `O(total ops)` read gets slower every day the user keeps using the app, which is the worst direction for a tool people live in.
4. **Does the cheap path stay cheap on the branch that does something?**
   An early return is not a budget.
   `oplog_select` had a guard for "nothing to send" and opened the whole workspace on any non-empty selection, so the fast path covered the idle device and the busy one paid everything.
5. **Does it hold a lock while it does this?**
   The ingest's census runs under the device-wide append flock, by necessity (a census taken before the lock could miss a concurrent writer).
   That makes its cost every other writer's problem, which is a reason to make it cheap rather than a reason to move it.
6. **Is a background thread actually invisible?**
   No. The UI reads the same disk and waits on the same workspace mutex.
   [`outl-tauri-shared/CLAUDE.md`](../crates/outl-tauri-shared/CLAUDE.md) → "Background passes yield, they do not race" owns that rule.

## Every client, or it does not count

A fix in one client is half a fix.
The census was reached by the desktop's status dot, mobile's 3 s poll and the TUI's `pending_by_peer` alike, because it lives under a shared command body.

- **Shared logic goes in `outl-actions` / `outl-tauri-shared` / `@outl/shared`**, so a performance fix lands once for every client.
  See [root `CLAUDE.md` → Shared logic](../CLAUDE.md#shared-logic-outl-actions).
- **A per-client polling interval is a per-client cost.**
  Mobile polls peers every 3 s, the desktop every 8 s; a read that is fine at one cadence is not automatically fine at the other.
- **The phone is the ceiling.**
  iOS kills an app that blocks the main thread (the scene-update watchdog) and jetsams one that allocates too much.
  A cost the desktop absorbs is a crash there, which is why both of this module's earlier rounds were bought by iOS and not by a laptop.

## How to measure

**On the device, on a real graph.**
A fixture reports nine ops and no problem.

A running process, by sample:

```sh
pgrep -f '/Applications/outl.app/Contents/MacOS/outl-desktop'
sample <pid> 10 -f /tmp/outl-sample.txt
# the section that matters:
sed -n '/Sort by top of stack/,$p' /tmp/outl-sample.txt | head -20
```

Read "top of stack" first: it is where CPU is actually being spent, as opposed to the call graph's depth.
Frames in `outl-desktop` above the system libraries are ours.

CPU and RSS over time, which is what shows a spike a single sample misses:

```sh
while :; do
  ps -o %cpu=,rss= -p <pid>
  sleep 2
done
```

A launch reports itself: `outl_core::boot_timing` writes one `info!` line per workspace open naming each phase, the delta size and the resident block count.
On iOS that lands in `$HOME/Library/Logs/outl-backend.log` inside the sandbox ([`docs/mobile-internals.md`](mobile-internals.md) → "The backend's log").

A one-off micro-benchmark against the real workspace, with no risk to it:

```sh
cp -R ~/outl-p2p/ops /tmp/ops-copy   # sidecars are dotfiles; cp -R takes them
# then a tiny crate with a path dependency on outl-core, pointed at the copy
```

**Copy, never open the live workspace** — a read path that persists a sidecar or mints an actor would change the thing being measured.

## Make the net structural

A timing assertion is flaky in CI and tells you nothing about *why*.
A structural one does both.

The pattern this repo uses: **delete the expensive artefact and fail if it comes back.**

- `a_selection_with_ops_to_send_still_costs_no_open`, `a_gap_resend_also_costs_no_open` (`outl-sync-iroh/src/oplog_select/tests.rs`) — the sidecars stay deleted, because a reroute through `JsonlStorage::open` rebuilds and persists them.
- `the_actor_census_neither_reads_nor_writes_the_node_index` (`outl-core/tests/index_census.rs`) — the same tell, for the census.
- `ops_are_read_back_from_census_offsets_without_opening_storage`, `the_timestamp_census_is_the_projection_of_the_offset_census` — the offsets address real ops, and the two census shapes cannot disagree about what the workspace holds.
- `Workspace::resident_text_count()` is `pub` for this reason: a downstream test can assert a read path did **not** force the whole workspace to materialise.
- `peer_status_cost.rs` (`outl-tauri-shared/tests/`) — the same signature one layer up: the status dot's call must leave the op log untouched, and a sidecar appearing is the proof it did not.

**Three questions, three kinds of test**, because no single one covers them:

| Question | Test | Catches |
|---|---|---|
| does it still do the right thing? | `reading_by_offset_returns_the_same_ops_as_opening_the_storage` | the cheap read and the read it replaced disagreeing about the op log |
| is it still cheap? | the no-open tests, `peer_status_cost.rs` | an expensive read coming back on any branch |
| is it cheap *once*? | `census_per_exchange.rs` | a caller re-reading what it already holds |

The first is the one that answers "did I break sync": what crosses the wire is op **bodies**, so it reads every variant back by offset and compares against `JsonlStorage::open` + `read_ops_at`, with an `Op::Edit` carrying a real Yrs delta and text holding a newline and non-ASCII.
Equal bodies mean sync behaviour cannot have moved.

The third reads the **source** of the call sites, which is the only way to count reads a type cannot bound.
It guards both directions and they fail differently: adding a read fails the test, while *collapsing* the initiator's two into one — the tidy-up that was correct for the responder and drops ops here, because its ingest sits between them — does not compile, since step 1 holds a clock and the selection needs a census.
The test records why the count is two, so nobody makes that collapse expressible.

**And cover the working branch, not just the fast one.**
`a_peer_that_is_current_costs_no_op_read` existed throughout this incident and passed throughout, because a converged peer returns early and never reaches the code that opened storage.
A fast-path test that skips the branch that does something is how a cost this size stays hidden.

## The journal stream batch

Page properties of a stream batch come from the one grouped property pass (`project_outlines_with_page_props`) instead of one whole-map scan per day.
Three tests, none covering another: equivalence (`stream_batch_page_properties_match_the_per_page_read`), cheap (`page_props_ride_the_same_single_pass_and_equal_page_properties` against the `scan_count` census) and cheap once (`stream_days_in_never_asks_the_per_page_property_scan`).
Not measured on a real graph or device in this change: the wall-clock figures for the batch (T1b) and for the 750k-op graph (T16) are still owed, and this page does not claim them.
