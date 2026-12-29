#!/usr/bin/env python3
"""Tests for scripts/fix-advisories.py. No network and no cargo."""

import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "fix-advisories.py"
spec = importlib.util.spec_from_file_location("fix_advisories", SCRIPT)
fa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fa)


def diagnostic(severity, name, version, advisory="RUSTSEC-1"):
    return json.dumps({"type": "diagnostic", "fields": {
        "severity": severity, "code": "vulnerability", "advisory": {"id": advisory},
        "graphs": [{"Krate": {"name": name, "version": version}}],
        "notes": ["Solution: Upgrade"]}})


def summary(errors):
    return json.dumps({"type": "summary", "fields": {"advisories": {"errors": errors}}})


class Parse(unittest.TestCase):
    def test_reads_errors_and_skips_warnings(self):
        out = "\n".join([diagnostic("error", "zbus", "5.19.0"),
                         diagnostic("warning", "serde", "1.0.229"), summary(1)])
        self.assertEqual(list(fa.parse(out)), [("RUSTSEC-1", "zbus", "5.19.0")])

    def test_a_run_with_no_summary_is_not_clean(self):
        with self.assertRaises(fa.CannotCheck):
            fa.parse("error: failed to fetch advisory database")

    def test_errors_it_cannot_read_are_not_clean(self):
        with self.assertRaises(fa.CannotCheck):
            fa.parse(summary(1))


class Fix(unittest.TestCase):
    """The lock is a line per crate; `bumps` maps a line to its update."""

    def run_fix(self, lock, bumps, bad):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Cargo.lock"
            path.write_text(lock)

            def check(root):
                lines = path.read_text().split()
                return {("RUSTSEC-1", *line.split("@")): "s" for line in lines if line in bad}

            def update(root, name, version):
                old = f"{name}@{version}"
                path.write_text(path.read_text().replace(old, bumps.get(old, old)))
                return old in bumps

            _, left = fa.fix(Path(tmp), check, update)
            return path.read_text(), left

    def test_keeps_a_bump_that_clears_the_advisory(self):
        lock, left = self.run_fix("zbus@5.0", {"zbus@5.0": "zbus@5.1"}, {"zbus@5.0"})
        self.assertEqual((lock, left), ("zbus@5.1", {}))

    def test_reverts_a_bump_that_lands_on_a_vulnerable_version(self):
        lock, left = self.run_fix("zbus@6.2", {"zbus@6.2": "zbus@6.6"}, {"zbus@6.2", "zbus@6.6"})
        self.assertEqual(lock, "zbus@6.2")
        self.assertEqual(len(left), 1)

    def test_one_stuck_crate_does_not_undo_the_other(self):
        lock, left = self.run_fix(
            "zbus@5.0 zbus@6.2", {"zbus@5.0": "zbus@5.1", "zbus@6.2": "zbus@6.6"},
            {"zbus@5.0", "zbus@6.2", "zbus@6.6"})
        self.assertEqual(lock, "zbus@5.1 zbus@6.2")
        self.assertEqual(list(left), [("RUSTSEC-1", "zbus", "6.2")])

    def test_a_check_that_dies_midway_restores_the_lock(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "Cargo.lock"
            path.write_text("zbus@5.0")

            def check(root):
                if path.read_text() != "zbus@5.0":
                    raise fa.CannotCheck("ran out of time")
                return {("RUSTSEC-1", "zbus", "5.0"): "s"}

            def update(root, name, version):
                path.write_text("zbus@5.1")
                return True

            with self.assertRaises(fa.CannotCheck):
                fa.fix(Path(tmp), check, update)
            self.assertEqual(path.read_text(), "zbus@5.0")


if __name__ == "__main__":
    unittest.main()
