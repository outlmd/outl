#!/usr/bin/env python3
"""Every crate the release publishes can actually be published.

`release.yml`'s `publish_crates` job runs `cargo publish -p <crate>` over a
hand-written list, in order. Two things break that list without touching it:

- a published crate gains a dependency on a workspace crate the list does
  not carry (`outl-actions` -> `outl-config` in #692, found only when the
  v0.14.0 tag died on crates.io with `no matching package named
  outl-config`, three crates already uploaded);
- a listed crate, or one it depends on, carries `publish = false`.

Both are visible from the manifests, so this fails on the PR instead.
The list is read from the workflow itself: a second copy here would be one
more place to forget.

Run: python3 scripts/check-publish-closure.py
"""

from __future__ import annotations

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = ROOT / ".github" / "workflows" / "release.yml"
LOOP = re.compile(r"^\s*for crate in ([a-z0-9 _-]+); do\s*$")
DEP_TABLES = ("dependencies", "build-dependencies")


def publish_list(workflow_text: str) -> list[str]:
    """The crates `publish_crates` uploads, in upload order."""
    job = workflow_text.split("\n  publish_crates:\n", 1)
    if len(job) != 2:
        raise SystemExit("release.yml has no `publish_crates` job")
    for line in job[1].splitlines():
        m = LOOP.match(line)
        if m:
            return m.group(1).split()
    raise SystemExit("`publish_crates` has no `for crate in ...; do` loop")


def workspace_paths(root_manifest: dict) -> dict[str, str]:
    """Workspace dependency name -> its path, for the internal crates."""
    deps = root_manifest.get("workspace", {}).get("dependencies", {})
    return {
        n: d["path"] for n, d in deps.items() if isinstance(d, dict) and "path" in d
    }


def internal_deps(manifest: dict, internal: dict[str, str]) -> set[str]:
    """Workspace crates `manifest` needs at build time (dev-deps excluded)."""
    tables = [manifest.get(t, {}) for t in DEP_TABLES]
    for target in manifest.get("target", {}).values():
        tables.extend(target.get(t, {}) for t in DEP_TABLES)
    found: set[str] = set()
    for table in tables:
        for name, spec in table.items():
            if isinstance(spec, dict):
                name = spec.get("package", name)
                if spec.get("path") or (spec.get("workspace") and name in internal):
                    found.add(name)
    return found


def problems(
    order: list[str], manifests: dict[str, dict], internal: dict[str, str]
) -> list[str]:
    """Every reason `cargo publish` would fail on `order`, as sentences."""
    out: list[str] = []
    seen: set[str] = set()
    for crate in order:
        manifest = manifests.get(crate)
        if manifest is None:
            out.append(f"{crate} is in the publish loop but is not a workspace crate")
            continue
        if manifest.get("package", {}).get("publish") is False:
            out.append(f"{crate} is in the publish loop but carries `publish = false`")
        for dep in sorted(internal_deps(manifest, internal)):
            if dep not in order:
                out.append(
                    f"{crate} depends on {dep}, which the publish loop does not upload "
                    f"(add it before {crate}, and drop its `publish = false`)"
                )
            elif dep not in seen:
                out.append(f"{crate} depends on {dep}, which the loop uploads after it")
        seen.add(crate)
    return out


def main() -> int:
    with (ROOT / "Cargo.toml").open("rb") as f:
        internal = workspace_paths(tomllib.load(f))
    manifests: dict[str, dict] = {}
    for name, path in internal.items():
        manifest = ROOT / path / "Cargo.toml"
        if manifest.exists():
            with manifest.open("rb") as f:
                manifests[name] = tomllib.load(f)
    order = publish_list(WORKFLOW.read_text())
    found = problems(order, manifests, internal)
    for p in found:
        print(f"::error file=.github/workflows/release.yml::{p}")
    if not found:
        print(f"publish closure ok: {' -> '.join(order)}")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
