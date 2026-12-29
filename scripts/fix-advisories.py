#!/usr/bin/env python3
"""Clear `cargo deny check advisories` with lockfile bumps, where one exists.

A new RustSec advisory turns the `cargo-deny advisories` CI job red on every
open PR at once, whatever the PR changed. Most of the time the fix is one
`cargo update -p <crate>`, so this applies it.

What it will not do is decide. It moves a crate only within the ranges our
manifests already accept, and never edits `Cargo.toml` or adds an `ignore` to
`deny.toml`. An advisory a bump cannot clear is reported: a pin of ours may be
in the way, and dropping one (libc, say) breaks a build this cannot see.

A bump that does not clear its advisory is reverted, so the lockfile only
changes for a fix.

Exit codes: 0 clean, nothing changed. 3 fixed by changing `Cargo.lock`.
1 advisories remain. 2 could not check (no cargo-deny, offline, broken lock).
"""

import argparse
import json
import subprocess
import sys
import time
from pathlib import Path

CLEAN, REMAINING, UNCHECKED, FIXED = 0, 1, 2, 3

# For the whole run. cargo-deny retries a dead network for minutes, and the
# Stop hook kills this at 120 s: running out here first is what guarantees a
# half-done bump is reverted.
BUDGET_SECONDS = 60
DEADLINE = time.monotonic() + BUDGET_SECONDS


class CannotCheck(Exception):
    """cargo-deny gave no verdict, which is never the same as a clean one."""


def parse(output):
    """Error-level findings as {(id, crate, version): solution}.

    Raises CannotCheck without the summary line cargo-deny ends a real run
    with: an offline run prints no findings either.
    """
    found, summary = {}, None
    for line in output.splitlines():
        try:
            entry = json.loads(line)
        except ValueError:
            continue
        fields = entry.get("fields", {})
        if entry.get("type") == "summary":
            summary = fields.get("advisories")
        if entry.get("type") != "diagnostic" or fields.get("severity") != "error":
            continue
        advisory = (fields.get("advisory") or {}).get("id") or fields.get("code", "?")
        notes = fields.get("notes") or []
        solution = next((n for n in notes if n.startswith("Solution:")), "Solution: none published")
        for graph in fields.get("graphs") or []:
            krate = graph["Krate"]
            found[(advisory, krate["name"], krate["version"])] = solution
    if summary is None:
        raise CannotCheck(output.strip()[-600:] or "cargo-deny printed nothing")
    if summary.get("errors") and not found:
        raise CannotCheck("cargo-deny reported errors this script could not read")
    return found


def run(root, *args):
    left = max(DEADLINE - time.monotonic(), 0.1)
    try:
        return subprocess.run(
            args, cwd=root, capture_output=True, text=True, check=False, timeout=left
        )
    except subprocess.TimeoutExpired as err:
        raise CannotCheck(f"`{' '.join(args[:2])}` ran out of time") from err


def check(root):
    try:
        done = run(root, "cargo", "deny", "--locked", "--format", "json", "check", "advisories")
    except OSError as err:
        raise CannotCheck(str(err)) from err
    return parse(done.stderr + done.stdout)


def update(root, name, version):
    return run(root, "cargo", "update", "-p", f"{name}@{version}").returncode == 0


def fix(root, check=check, update=update):
    """Bump each flagged crate, keeping only the bumps that help."""
    lock = root / "Cargo.lock"
    before = found = check(root)
    for name, version in sorted({key[1:] for key in before}):
        saved = lock.read_bytes()
        try:
            left = check(root) if update(root, name, version) else found
        except BaseException:
            lock.write_bytes(saved)
            raise
        # Fewer findings and no new one: a bump must not trade advisories.
        ids = {key[:2] for key in found}
        if len(left) < len(found) and {key[:2] for key in left} <= ids:
            found = left
        else:
            lock.write_bytes(saved)
    return before, found


def describe(found):
    return "\n".join(
        f"  {advisory}  {name} {version}\n    {solution}"
        for (advisory, name, version), solution in sorted(found.items())
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    root = parser.parse_args().root
    try:
        before, left = fix(root)
    except CannotCheck as err:
        print(f"could not check advisories: {err}")
        return UNCHECKED
    cleared = {key: value for key, value in before.items() if key not in left}
    if cleared:
        print(f"Cleared by updating Cargo.lock:\n{describe(cleared)}")
    if left:
        print(f"Still open, no compatible bump clears it:\n{describe(left)}")
        return REMAINING
    return FIXED if cleared else CLEAN


if __name__ == "__main__":
    sys.exit(main())
