# The roadmap is an issue

[Issue #376](https://github.com/outlmd/outl/issues/376) is the roadmap.
It is edited by hand, and nothing generates it.

## How to keep it

- A line is an open issue, `- [#N](link) Title`, under its lane (In progress, Now, Next, Later) and a theme in bold.
- Moving work means moving its line.
- Closing an issue means deleting its line.
  What shipped lives in [`CHANGELOG.md`](../CHANGELOG.md), not here.
- Priority is the issue's `priority:` label, not where the line sits.
- A new issue lands in Later until someone moves it.

The bookkeeping is the `roadmap-keeper` agent's (`.claude/agents/roadmap-keeper.md`), run through `/roadmap` in Claude Code.
It drops lines for closed issues, files open issues missing from the roadmap into Later, refreshes titles and the `· needs design` marker, and never moves a line between lanes unless asked (`/roadmap apply move #612 to Now`).
Without `apply` it shows the diff and writes nothing.

It runs only for someone with write access to `outlmd/outl`: `/roadmap` checks `gh api repos/outlmd/outl` before the agent starts, and the agent checks again.
That check is a courtesy.
The boundary is GitHub, which refuses the edit to anyone without write access.

## Why there is no board

Until 2026-12-13 a GitHub Project board owned `Status`, and `scripts/roadmap.py` rendered this issue from it every six hours.
That fixed two hand-edited copies drifting apart, by making one of them output.
It cost a PAT with `project` and `repo` scope, a cron, a drift check in CI and a generator with its own test suite.

The board was deleted and the issue kept, so where work stands still has [one owner](contributing.md#one-owner-per-fact--link-dont-duplicate).
What went with it: nothing moves a closed issue out or files a new one in on a schedule.
Someone runs `/roadmap` after closing or triaging issues instead.
