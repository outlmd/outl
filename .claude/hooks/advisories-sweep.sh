#!/usr/bin/env bash
# Stop hook: keep the `cargo-deny advisories` CI job green.
#
# An advisory is published against code nobody changed, so the job goes red
# on every open PR at once and the PR author finds out from CI.
# `scripts/fix-advisories.py` clears it with a lockfile bump when one exists.
# When none does, this hands Claude the finding: choosing between holding a
# dependent back, lifting a pin and an `ignore` takes reading why the pin is
# there.
#
# Stop and not PostToolUse because the trigger is the advisory database
# moving, not an edit. The stamp keeps it to one check per lockfile state
# every 6 hours, since each check fetches that database.
#
# Exiting 2 sends Claude back to work. `stop_hook_active` is set on re-entry,
# where this reports and stands down, so an advisory with no fix cannot loop.

# shellcheck disable=SC2016  # backticks in the messages are markdown.
set -uo pipefail

event_json=$(cat)
case "$event_json" in
  *'"stop_hook_active":true'*|*'"stop_hook_active": true'*) exit 0 ;;
esac

repo_root="${CLAUDE_PROJECT_DIR:-$(git rev-parse --show-toplevel 2>/dev/null)}"
[ -n "$repo_root" ] && cd "$repo_root" || exit 0
[ -f scripts/fix-advisories.py ] || exit 0
command -v cargo-deny >/dev/null 2>&1 || exit 0

# A lockfile mid-merge is not ours to rewrite.
git_dir=$(git rev-parse --git-dir 2>/dev/null) || exit 0
for state in MERGE_HEAD CHERRY_PICK_HEAD REVERT_HEAD rebase-merge rebase-apply; do
  [ -e "$git_dir/$state" ] && exit 0
done

stamp=".claude/.advisories-stamp"
state_hash() { cat Cargo.lock deny.toml | git hash-object --stdin; }
if [ -n "$(find "$stamp" -mmin -360 2>/dev/null)" ] && [ "$(cat "$stamp")" = "$(state_hash)" ]; then
  exit 0
fi

output=$(python3 scripts/fix-advisories.py 2>&1)
status=$?

case "$status" in
  0) state_hash > "$stamp"; exit 0 ;;
  3)
    state_hash > "$stamp"
    printf '%s\n\n' "$output" >&2
    printf 'This hook changed Cargo.lock. Tell the user, look at `git diff Cargo.lock`\n' >&2
    printf 'for unrelated downgrades, and run `cargo check --workspace --locked`.\n' >&2
    exit 2 ;;
  1)
    state_hash > "$stamp"
    printf '%s\n\n' "$output" >&2
    printf 'CI fails on this for every PR. Find what holds the crate back with\n' >&2
    printf '`cargo update --dry-run -p <crate>@<version> --precise <patched>`, then\n' >&2
    printf 'hold back or bump the dependent that pulls it in. Read the comment on a\n' >&2
    printf 'pin before touching it: libc is pinned for the iOS build. An `ignore` in\n' >&2
    printf 'deny.toml is the last resort and the user decides it.\n' >&2
    exit 2 ;;
  # No verdict (offline, no database). Stamped too: a dead network costs the
  # script's full time budget, and paying that on every turn is worse than
  # waiting for the next window. CI still checks.
  *) state_hash > "$stamp"; exit 0 ;;
esac
