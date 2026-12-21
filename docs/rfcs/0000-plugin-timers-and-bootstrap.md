# RFC 0000 — Plugin timers and bootstrap: a plugin can run on a schedule, and the host owns the clock

|                   |                                                                                                                                                                                                                                                       |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Status**        | Draft                                                                                                                                                                                                                                                 |
| **Issue**         | none yet: the number is the issue or PR number, which exists only after it is opened. Rename this file then                                                                                                                                         |
| **PR**            | none yet                                                                                                                                                                                                                                              |
| **Date**          | 2026-12-20                                                                                                                                                                                                                                            |
| **Reference doc** | [`docs/plugin-api.md`](../plugin-api.md) (Bootstrap and timers), [`docs/plugins.md`](../plugins.md) → Capabilities per client, [`docs/plugin-architecture.md`](../plugin-architecture.md) → Bootstrap and timers, `crates/outl-plugins/CLAUDE.md`, `crates/outl-tauri-shared/CLAUDE.md` |
| **Invariant**     | root `CLAUDE.md` invariants 7 and 9 (a plugin edit is an ordinary op, stamped `plugin:<id>@<device>`); `crates/outl-plugins/CLAUDE.md` → Bootstrap and timers                                                                                         |
| **Guarded by**    | `timers_below_minimum`, `timers_bad_every`, `timers_require_capability`, `bootstrap_requires_capability` (`crates/outl-plugins/src/manifest.rs`); `crates/outl-plugins/src/schedule.rs` tests; `bootstrap_runs_once_after_load_and_notifies`, `reload_runs_bootstrap_once_and_timer_one_interval_later`, `bootstrap_failure_does_not_block_other_plugins`, `due_timer_runs_and_collapses_missed_ticks`, `a_run_that_changed_nothing_does_not_notify`, `timer_skipped_while_backgrounded_then_runs_once_on_resume`, `backgrounded_thread_with_overdue_timer_does_not_spin` (`crates/outl-tauri-shared/tests/plugin_timers.rs`); `cli_does_not_grant_timer_or_bootstrap` (`crates/outl-cli/src/cmd/plugin.rs`); `bootstrap_runs_once`, `timer_runs_when_due`, `timer_waits_while_in_insert_mode` (`crates/outl-tui/src/actions/plugin_timers.rs`); `property_value_link_is_a_backlink`, `property_value_tag_is_not_a_backlink`, `rename_rewrites_property_value_links` (`crates/outl-actions`) |

## Why

A plugin only ran when a person asked.
A command from the palette, an op hook after an edit, a page view the user opened.
Nothing let a plugin do work on its own.

The first plugin that needs it is Todoist sync.
Todoist can call a webhook when a task changes, and a local app has no public address to receive one.
The only way to see a change made on the phone is to ask Todoist, again and again.
Without a clock the user has to open the palette and run "sync" by hand, and the two sides drift apart until they do.

Two smaller gaps came with it.
A plugin could not do a first pass when outl starts, so state it keeps (a cursor, a cache) was cold until the first command ran.
And a property such as `scheduled:: [[2026-12-20]]` linked nowhere: the page `2026-12-20` showed no backlink, so a sync plugin that writes dates as properties produced blocks that the day page could not see.

## What we chose

The manifest declares the work and the host owns the clock.
The plugin never sees a timer.

**Manifest.**
Two new `contributes` keys, each gated by its own capability.

```json
{
  "capabilities": ["slash-command", "bootstrap", "timer"],
  "contributes": {
    "commands": [{ "id": "todoist-sync", "title": "Todoist: sync now" }],
    "bootstrap": ["todoist-sync"],
    "timers": [{ "command": "todoist-sync", "every": "5m" }]
  }
}
```

`bootstrap` is a list of command ids.
`timers` is a list of `{ command, every }`.
Both must name a command declared in `contributes.commands`.
`every` matches `^[1-9][0-9]*[smh]$` and may not be shorter than 60 seconds, so `30s` parses and is refused by the minimum with its own error.
A command is listed at most once in each key.
Declaring `bootstrap` or `timers` without the matching capability is a manifest error.

**One scheduler.**
`outl_plugins::schedule::TimerSchedule` is pure: it takes an `Instant` and returns the commands that are due.
`PluginHost::bootstrap_commands`, `timers`, `due_timers(now)` and `next_timer_due` expose it, and every client uses these four calls.
The host only lists and schedules.
A client calls `due_timers(now)` and sends each result through the same path as a palette command, `run_command`.

**Rules of the clock.**

- The first due time after a load is `load_time + every`. A timer never fires in the same breath as bootstrap.
- After a run, `next_due = now + every`, never `+= every`. A long gap (a laptop asleep, an app in the background) yields one run, not a burst.
- Bootstrap runs on every fresh host load: app start, reload after a config edit, enable, install. Commands run in manifest order, one plugin after the other.
- A failing bootstrap or timer is logged and does not stop the other plugins or the request that triggered the load.
- The clock is monotonic (`Instant`). After a long sleep the next tick can be up to one interval late. Bootstrap covers the start-up case.

**A background run is quiet.**
It never shows a toast, except in the TUI, which shows `notify` toasts and one failure toast per failing command.
The result goes to `tracing`.
The UI refreshes only when the run applied ops: desktop emits `workspace-reconciled`, mobile emits `plugin-ran`, and both drop the backlink index only when something changed.

**Latency on desktop and mobile.**
Bootstrap runs inline on the plugin thread, before the request that triggered the load is served.
Timers run on that same single thread.
A slow plugin fetch (a Todoist bootstrap, say) delays the first plugin request after launch, and a running timer queues every other plugin request behind it: toolbar, page view and op hooks wait up to the plugin's `timeoutMs`.
This is accepted, because `PluginHost` is `!Send` and there is one thread per workspace.

**Per client.**

| Client | Bootstrap | Timers | Where it runs |
|---|---|---|---|
| Desktop | yes | yes | the plugin thread in `outl-tauri-shared`, which waits on its channel with `recv_timeout(min(next due, 15 s))` |
| Mobile | yes | yes, **only in the foreground** | the same thread. In the background nothing runs. On return to foreground (`plugin_set_foreground(true)`) the thread evaluates once, so a missed interval runs once |
| TUI | yes | yes | the event loop, after each frame. Neither runs in Insert mode, and both wait for Normal mode without losing the tick |
| CLI | no | no | `outl plugin run` runs the one command you named. `cli_capabilities()` does not grant `bootstrap` or `timer`, so the loader drops both |

**Backlinks from property values.**
`mentions_of` now also reads the block's properties.
Only `[[x]]` tokens in a value count, with namespace ancestors, the same as in text.
A `#tag` in a value is not a mention: `color:: #ff0000` must not create a page `ff0000`.
`from-template` stays special-cased and yields only its provenance key.
Both index builders (in memory and from disk) call the same function, so they agree.
Because a value can now be a backlink, a page rename or merge rewrites `[[old]]` inside property values too, with `set_property`, in the same batch as the text edits.
Without that, the renamed page would silently lose its property backlinks.
Page-root properties such as `alias::` are not rewritten: backlinks never indexed them.

## Why not the alternatives

**An imperative `ctx.schedule.every(...)` in the plugin.**
It needs a live timer inside the JS context, and that context is rebuilt on every turn and does not exist on the CLI.
The host could not list, cap or pause it: a plugin could ask for a one-second loop.
A manifest key can be validated at install, shown to the user next to the capability that grants it, and ignored by a client that does not implement it.

**`boa_runtime` timers (`setTimeout`, `setInterval`).**
Boa is pure ECMAScript here, and the runtime model is describe, then apply: writes are buffered and applied after the handler returns.
A callback that fires later has no turn to apply its writes in.
It would also run while the app is in the background on mobile.

**A TUI plugin thread now.**
The desktop and mobile clients keep `PluginHost` on a dedicated thread because it is `!Send`.
The TUI owns `Workspace` by value, with around 374 references, and swaps it wholesale on a peer sync.
Moving plugins to a thread there is a rewrite of its ownership model and has nothing to do with timers.
So the TUI runs due commands synchronously after each frame.
The cost is a stall bounded by the plugin's `timeoutMs` while a slow fetch runs.
A thread stays a follow-up if that stall shows up in practice.

**`+= every` scheduling, to catch up on missed ticks.**
Sync is idempotent and wants the latest state, not one run per missed interval.
Catch-up after a day in the background would be 288 runs of a 5 minute timer.

**Rewriting nothing on rename.**
It is the smaller change, and it leaves every property backlink pointing at a page that no longer exists after a rename.
That is a data-loss shaped bug, so the rewrite is part of the change.
