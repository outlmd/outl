#!/usr/bin/env bash
# CI counterpart to `.claude/hooks/file-size-guard.sh`.
#
# The hook is a `PostToolUse` hook, which means it only ever runs when
# *Claude Code* edits a file. A human in an editor, a Copilot PR, a
# dependabot bump — none of them pass through it. The repo's file-size
# discipline was therefore a property of who happened to be typing, and
# the divergence shows: `Journal.tsx` reached 3,212 lines without one
# warning ever being emitted, because it is TypeScript and the hook only
# read `.rs` until 2026-09.
#
# This script is the half that runs for everyone.
#
# ## Ratchet, not a cliff
#
# 66 files are already at or past the 600-line threshold. Failing on all
# of them would make this job permanently red, which trains everyone to
# ignore it — the failure mode that makes a guard worse than no guard.
#
# So the existing debt is frozen in `.github/file-size-baseline.txt` and
# the rule is directional:
#
#   - a file NOT in the baseline that crosses the threshold → FAIL
#   - a file in the baseline that grows past its recorded size → FAIL
#   - a file in the baseline that shrinks → PASS, with a nudge to
#     re-record the lower number so the ratchet tightens
#
# Existing large files stay editable — you simply cannot make them
# bigger. The baseline only moves down.
#
# Usage:
#   scripts/check-file-size.sh            # check (CI mode)
#   scripts/check-file-size.sh --update   # rewrite the baseline

set -uo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
baseline_file="${repo_root}/.github/file-size-baseline.txt"

# Matches the hook's "warning" threshold. A file at or past this is
# either recorded in the baseline or a new violation.
THRESHOLD=600

# Emit `<lines> <repo-relative-path>` for every source file we police,
# regardless of size.
scan() {
  cd "$repo_root" || exit 1
  # `-prune` rather than `-not -path`: the latter filters results but still
  # walks into node_modules/ and target/, which is most of the bytes on disk.
  find crates \
    \( -path '*/target' -o -path '*/node_modules' -o -path '*/dist' -o -path '*/gen' \) -prune \
    -o \( -name '*.rs' -o -name '*.ts' -o -name '*.tsx' \) \
    -print0 \
  | xargs -0 -r wc -l 2>/dev/null \
  | awk 'NF >= 2 && $2 != "total" { print $1, substr($0, index($0, $2)) }'
}

# Filter a `scan` down to the files at or past the threshold, sorted by
# path so the baseline diffs cleanly.
oversized() {
  awk -v t="$THRESHOLD" '$1 >= t' | sort -k2
}

# A scan that matched nothing is a broken scan, not a clean repo. Without
# this the script prints "PASS: 0 file(s)" and exits 0 when `crates/` was
# renamed, the checkout is partial, or `find` failed — the ratchet silently
# stops ratcheting. `set -e` is deliberately absent (the loop below needs to
# keep going past a missing baseline row) and `wc -l 2>/dev/null` swallows
# errors, so nothing else would catch it.
#
# The check is on *source files found*, not on files over the threshold:
# the oversized set is allowed to be empty, otherwise the ratchet could
# never be tightened all the way down.
scanned=$(scan)
if [ -z "$scanned" ]; then
  echo "error: scanned 0 source files under crates/. Expected hundreds." >&2
  echo "Something is wrong with the checkout or the find filters, not with the repo." >&2
  exit 1
fi

if [ "${1:-}" = "--update" ]; then
  # Build into a temp file and move it into place only once the scan
  # succeeded. Writing straight to `$baseline_file` truncates it first, and
  # a failed scan used to leave a header-only baseline on disk — after which
  # every one of the 66 recorded files reads as a new violation on the next
  # CI run.
  tmp=$(mktemp)
  trap 'rm -f "$tmp"' EXIT

  {
    cat <<HEADER
# Files at or past ${THRESHOLD} lines, frozen as a ratchet.
# Regenerate with: scripts/check-file-size.sh --update
#
# This file records existing debt so CI can block *growth* without
# blocking every edit to a file that was already too big. Numbers
# here should only ever go down. Adding a row is not a normal part
# of landing a change — it means a new file crossed the line, and
# the split should happen instead.
#
# Three rows have been raised on purpose. They are named in the script
# that writes this header, not in the file, because --update rewrites
# the file from scratch and would drop a note added by hand:
#
#   frontend-shared/src/api/types.ts  717 -> 750  (issue 275)
#                                     674 -> 676  (issue 488)
#     The hand-written Rust<->TS wire mirror. It grows when the wire
#     grows; splitting it to save 20 lines would refactor every
#     client's type contract. The pins in outl-tauri-shared/tests/
#     are what keep it honest, not its length.
#     The second raise is two lines: PasteReply moved to api/paste.ts
#     to sit with the two wrappers that return it, and what stayed
#     behind is the re-export that keeps the import path unchanged.
#     The same move took commands.ts down by 41 lines.
#     The third raise is 34 lines for DroppedEdit plus the PageView
#     field that carries it (issue 473): a keystroke whose target block
#     had left the tree. It is the registered reason above, verbatim -
#     the wire grew, so the mirror grew. The pin is wire_types.rs's
#     dropped_edit_matches_its_interface.
#                                     707 -> 711  (issue 572)
#     The fourth raise is four lines, and three of them are the comment
#     saying where the type went: RemindFields is declared in
#     commands-reminders.ts beside parseRemindRule / formatRemindRule,
#     the arrangement PasteReply already has, so what is left here is
#     the re-export that keeps the import path one. The pin is
#     wire_types.rs's remind_fields_match_their_interface, and
#     commands-reminders.ts joined ts_parser::MIRROR_FILES so the
#     declaration is read rather than merely moved out of sight.
#
#   outl-desktop/src-tauri/src/lib.rs  616 -> 618  (issue 572)
#     Two lines: the two reminder-authoring commands in the
#     invoke_handler list (their names join an existing import line).
#     The file is a registration list, and the rule it registers under
#     is that a client takes a whole command module or declares the gap
#     - so a shared module gaining two commands grows both clients by
#     the same two lines, by design. Splitting the handler list to
#     avoid that would put half a registration in another file, which
#     is the state command_parity.rs exists to catch.
#
#   frontend-shared/src/api/commands.ts  859 -> 861  (issue 572)
#     Two names in the existing re-export block: parseRemindRule and
#     formatRemindRule, the pair that reads and writes a remind:: rule
#     for the mobile picker that replaced a window.prompt. The bodies
#     are in commands-reminders.ts, where every other reminder wrapper
#     already lives; these two lines are what keeps
#     @outl/shared/api/commands the single import path, which is the
#     reason the split file exists at all.
#     (No backticks in this block — the header is written through an
#     unquoted heredoc, so one becomes a command substitution and the
#     sentence silently loses the word.)
#
#   outl-tui/src/state.rs  976 -> 983  (issue 275)
#     One memo field. The nested-pages rows cost two full-workspace
#     node scans and the TUI render path runs every frame, so
#     uncached that was a per-frame cost on a 64k-node workspace.
#
#   outl-actions/src/sync.rs  673 -> 683
#     A stop flag for FileSyncTransport. Its polling thread owned the
#     Sender it was handed, so dropping the Receiver never ended it on
#     a quiet workspace. The desktop is who that cost: a workspace swap
#     replaces the transport, so every swap left a two-second poller
#     running for the life of the process, and shutdown was a no-op
#     comment claiming otherwise. The ten lines are the field, the
#     clone into the thread, the per-tick check and the store.
#     Splitting a 673-line file to land a leak fix is the larger
#     change, not the smaller one.
#
#     (No backticks in this block: the heredoc below is deliberately
#     unquoted so it can interpolate THRESHOLD, which means a backtick
#     here runs as a command and silently empties the words around it.)
#
#   outl-actions/src/page.rs  682 -> 689  (issue 473)
#     The dispatch branch that routes a reopened-by-slug page out of the
#     trash: open_or_create already computes the deterministic root id
#     at this point, so checking whether it is trashed and handing off
#     to the revive helper is seven lines in the one place that already
#     decides what a slug resolves to. The revival logic itself (and its
#     tests) is a sibling module, same split as the existing page_merge
#     and page_repair siblings, so page.rs only pays for the call site.
#
#   outl-mobile/src/components/Journal.tsx  1798 -> 1804  (issue 16)
#     Six lines to wire a ((blk-...)) ref resolver: one import, two
#     comment lines, the const, the resolve call in applyView, and the
#     prop on BlockRow. The logic is not here - Journal.embeds.ts is 110
#     lines and its test 196, and the module owns the signal too, so the
#     component holds no state for this feature. Mobile printed raw
#     handles on every ref because this client never called
#     resolveEmbeds; the backend and the renderer both already had it.
#     What is left in Journal.tsx is a state and effects question (edit
#     lifecycle, sync signals, native bridges, the sheet stack), which
#     outl-mobile/CLAUDE.md records as wanting its own plan - phases 1-3
#     of issue 265 already took the movable half. Extracting more of it
#     to pay for six lines is the larger change, and the silent failure
#     it risks is a destructured prop frozen at first render.
#
#   outl-mobile/src/components/Journal.tsx  1790 -> 1801  (cross-block caret nav)
#     Eleven lines of call site, the same shape as the embeds raise
#     above and for the same reason: one import, two comment lines, the
#     const with its three deps, a blank, the prop on BlockRow and the
#     one call in onTextareaMount. The logic is not here -
#     Journal.caret-nav.ts is 112 lines and its test 120, and the module
#     owns the pending-caret signal too, so the component holds no state
#     for the feature. The decision is not even in this crate: it is
#     @outl/shared/caret-nav, shared with the desktop and mirroring
#     outl-tui's cross_block_step, which is the point - the arrows
#     stopped at the block boundary here while the terminal walked the
#     outline as one document.
#     The caret deliberately does NOT ride a prop: threading one down
#     through BlockRow and BlockBody to reach the textarea is three more
#     call sites in this file, not fewer, and a destructured prop frozen
#     at first render is the silent failure the embeds note names.
#     Extracting more of the edit lifecycle to pay for eleven lines is
#     the larger change that outl-mobile/CLAUDE.md records as wanting
#     its own plan.
#
#   outl-mobile/src/components/Journal.tsx  1642 -> 1648  (issue 564)
#     Six lines of call site for the incoming block-ref count: two
#     imports, the controller, the two props on BlockRow and the sheet
#     mount. The state (open id, lazy load, stale-reply token) is in
#     Journal.blockRefs.ts, the sheet is its own component, and the count
#     fetch is a kind in Journal.embeds.ts, so the component holds no
#     state for the feature. Extracting more of the edit lifecycle to pay
#     for six lines is the larger change.
#
#   outl-tauri-shared/src/wrappers/catalog.rs  596 -> 611  (issue 564)
#     Two entries in block_commands: block_ref_counts and
#     block_ref_backlinks. The catalog is the single declaration of the
#     Tauri command surface and each entry carries its own doc comment
#     and typed signature, so a shared module gaining two commands grows
#     it by design. Both clients take the commands through the same
#     macro, and command_parity.rs is what keeps the list honest.
#
# None of these arguments generalises. A further raise makes its own case.
HEADER
    printf '%s\n' "$scanned" | oversized
  } > "$tmp"

  found=$(grep -vc '^#' "$tmp")

  mv "$tmp" "$baseline_file"
  trap - EXIT
  echo "baseline updated: $found files at or past ${THRESHOLD} lines"
  exit 0
fi

if [ ! -f "$baseline_file" ]; then
  echo "error: $baseline_file is missing. Generate it with: scripts/check-file-size.sh --update" >&2
  exit 1
fi

current=$(printf '%s\n' "$scanned" | oversized)

violations=()
shrunk=0
total=0

while read -r lines path; do
  [ -n "$path" ] || continue
  total=$((total + 1))
  recorded=$(awk -v p="$path" '$2 == p { print $1 }' "$baseline_file")

  if [ -z "$recorded" ]; then
    violations+=("  $path — $lines lines (not in baseline)")
  elif [ "$lines" -gt "$recorded" ]; then
    violations+=("  $path — $lines lines, baseline $recorded (+$((lines - recorded)))")
  elif [ "$lines" -lt "$recorded" ]; then
    shrunk=$((shrunk + 1))
  fi
done <<< "$current"

if [ "${#violations[@]}" -gt 0 ]; then
  echo "FAIL: ${#violations[@]} file(s) over the ${THRESHOLD}-line ratchet"
  echo
  printf '%s\n' "${violations[@]}"
  cat >&2 <<'MSG'

How to split a file this size: docs/architecture.md, or the
`refactor-architect` agent.

If the growth is genuinely unavoidable, say so in the PR and run
`scripts/check-file-size.sh --update` — that raises the ceiling
permanently, so it needs a reason a reviewer agrees with.
MSG
  exit 1
fi

echo "PASS: $total file(s) at or past ${THRESHOLD} lines, none grew."

if [ "$shrunk" -gt 0 ]; then
  echo
  echo "note: $shrunk file(s) shrank below their recorded size."
  echo "Run 'scripts/check-file-size.sh --update' to tighten the ratchet."
fi
