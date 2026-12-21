# RFC 0760: A plugin run never holds the workspace while it waits

|                   |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Status**        | Draft                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| **Issue**         | None                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| **PR**            | Not opened yet; the number follows the PR, as for the RFCs above                                                                                                                                                                                                                                                                                                                                                                                                                      |
| **Date**          | 2026-12-21                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| **Reference doc** | [`docs/plugin-architecture.md`](../plugin-architecture.md) (The user can edit during a run), [`docs/plugin-api.md`](../plugin-api.md), `crates/outl-plugins/CLAUDE.md` (A turn is three steps), `crates/outl-tauri-shared/CLAUDE.md` (A plugin run never holds the workspace)                                                                                                                                                                                                         |
| **Invariant**     | root `CLAUDE.md` invariants 1 and 8 (the op log is the source of truth, and a projection never deletes content the log has not seen); the workspace `Mutex` is the outermost lock                                                                                                                                                                                                                                                                                                       |
| **Guarded by**    | `crates/outl-plugins/src/host/turn_tests.rs`, `turn_durability_tests.rs`, `turn_sweep_tests.rs`; `the_user_edits_while_a_plugin_waits_and_the_edit_survives`, `a_workspace_swap_mid_run_applies_nothing`, `a_reload_mid_run_still_applies` (`crates/outl-tauri-shared/tests/plugin_nonblocking.rs`); `only_the_pages_a_run_touched_are_written`, `a_page_trashed_while_the_plugin_ran_is_not_resurrected`, `the_undo_step_never_predates_an_edit_made_while_the_plugin_ran` (`crates/outl-tauri-shared/tests/plugin_touched_pages.rs`); `nothing_is_recorded_when_the_user_edited_after_the_apply` (`history_external`); `a_plugin_command_projects_only_the_pages_it_touched` (`crates/outl-tui`) |

## Why

Clicking a plugin's toolbar button froze the desktop for about 2.5 minutes, on a workspace with 6,638 pages.
Three things stacked:

1. `plugin_run` was a synchronous Tauri command, so it waited on the main thread.
2. The plugin thread held the workspace `Mutex` across the JS, the HTTP the JS waited on, and the re-projection.
3. The re-projection rewrote every page, and each page scanned the whole tree.

The first two are one decision: the plugin runs inside the lock, because that is the easy way to give a plugin a consistent view.
The third is a consequence of not knowing which pages a run changed.

## What we chose

**A turn is three steps and only the first and last touch the workspace.**
Snapshot (copy out what the JS reads, under the lock), run (the JS and its HTTP, no lock), apply (under the lock).
`PluginHost` exposes the steps (`TurnSnapshot::capture`, `run_command_turn`, `apply_turn`, `abandon_turn`, and the hook, read-later and page-view siblings), and `run_command`, `sync_hooks` and the other old entry points are those calls back to back, so the TUI and CLI are unchanged.

**The user can edit while the plugin runs, so the apply judges every intent first.**
An intent whose target the user changed since the snapshot is skipped, reported in `errors`, and not counted as applied.
All verdicts for a turn are computed before the first intent is applied, so the plugin's own earlier write cannot make a later one look stale.

**The apply is one batch** (`Workspace::begin_batch`): one append per destination instead of one fsync per intent, and a flush failure is reported.

**The plugin's own ops are remembered, not skipped by moving a cursor.**
`own_ops` holds their timestamps; the `onOp` sweep skips them and forgets them as it passes.
Commands, bridge commands and read-later no longer move `last_seen`, because that would swallow a user op that landed during the run.

**A run applies only to the workspace it was snapshotted from.**
`Workspace::root` is the identity.
A swap abandons the run: nothing is applied and the sweep is not advanced, but its `ctx.storage` writes are kept, because the JS may already have written to a remote service and records that there.
A peer reload keeps the root and does not abandon.

**Re-projection is by touched page.**
`PluginRun::touched_pages` lists the live pages a run changed: the page of every moved or deleted block before the apply, and of every op the plugin wrote after it.
The client writes those through the same guarded writer, one lock per page, skips a page that is no longer live, and stops if the root changed.

**Undo is recorded last, and only if it is still true.**
The apply slice renders the on-screen page right before and right after the apply.
The command body records the step under the workspace lock only if the page still renders to that "after".

**The commands are async** on both GUI clients, through `offload::run`.

## Why not the alternatives

**Keep the lock and make the run faster.**
The run is waiting on a server. There is nothing to speed up, and every second of it is a second the user cannot type.

**Merge a stale write instead of skipping it.**
A plugin that emitted `edit(id, "x")` meant "replace the text I read". If the user typed meanwhile, merging two whole-text replacements has no right answer, and the wrong one silently eats the user's text. Skipping loses the plugin's change and says so; the plugin can run again.

**Optimistic retry of the whole run.**
A run with side effects on a server (a created task) cannot be replayed. A skipped write is the cheaper failure.

**Re-project everything but in the background.**
It still scans 6,638 pages per run to write a handful, and it races the user's own projection. Knowing the touched pages is cheaper and removes the race.

## The opposite direction

**Tree to `.md`.**
Only touched pages are written, each through `apply_page_md_with_sidecar_guarded`, so invariant 8 holds: a page whose `.md` holds content the log has not seen is refused and reported, never overwritten.
A page the user trashed during the run is skipped, so a deleted page's `.md` is not recreated.

**What got worse.**
A run can now lose a write to a concurrent user edit, where before it always applied (and could overwrite the user, who could not edit while the run held the lock).
A plugin that mirrors state to a server (Todoist sync) cannot see in the same turn which writes were skipped. From API 1.2 it learns on its next run through `ctx.writes` (see [Rejected writes](../plugin-api.md#rejected-writes-api-12)), and must not guess by re-reading blocks: an old value there means either skipped or edited back by the user.
The move check also compares the page slug for top-level blocks, so renaming a page mid-run skips a move of its top-level blocks.

## How it cannot regress

1. **The rule.** `crates/outl-plugins/CLAUDE.md` ("A turn is three steps") and `crates/outl-tauri-shared/CLAUDE.md` ("A plugin run never holds the workspace") state it where the code is edited.
2. **The tests.** Named in **Guarded by**. They stage the in-flight run with a loopback server whose response the test holds back, and synchronise on channels, so a regression that holds the lock across the run makes the user's edit time out instead of passing by luck.
3. **Lock order** stays workspace, then history, then backlink index, as in `crates/outl-tauri-shared/CLAUDE.md`.

## Scope

Desktop, mobile, TUI and CLI share the host.
The TUI and CLI stay synchronous, since they own the workspace by value; the TUI re-projects `touched_pages` instead of every page, and read-later keeps the full sweep.
