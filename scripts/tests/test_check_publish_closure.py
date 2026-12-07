#!/usr/bin/env python3
"""Pins for `scripts/check-publish-closure.py`.

v0.14.0 died in `publish_crates` after uploading three crates, because
`outl-actions` had started depending on `outl-config`, which carried
`publish = false` and was not in the loop. These cases fail if the check
stops seeing that shape, or stops reading the loop from `release.yml`.

Run: python3 scripts/tests/test_check_publish_closure.py
"""

import importlib.util
import os
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
SCRIPT = os.path.join(ROOT, "scripts", "check-publish-closure.py")

spec = importlib.util.spec_from_file_location("check_publish_closure", SCRIPT)
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)

INTERNAL = {
    "core": "crates/core",
    "config": "crates/config",
    "actions": "crates/actions",
}


def manifest(deps=None, publish=None, dev=None):
    m = {"package": {"name": "x"}, "dependencies": deps or {}}
    if publish is not None:
        m["package"]["publish"] = publish
    if dev:
        m["dev-dependencies"] = dev
    return m


class PublishClosure(unittest.TestCase):
    def test_a_dependency_the_loop_does_not_upload_is_refused(self):
        manifests = {
            "core": manifest(),
            "config": manifest(publish=False),
            "actions": manifest(
                {"core": {"workspace": True}, "config": {"workspace": True}}
            ),
        }
        found = check.problems(["core", "actions"], manifests, INTERNAL)
        self.assertEqual(len(found), 1)
        self.assertIn("actions depends on config", found[0])

    def test_a_listed_crate_with_publish_false_is_refused(self):
        manifests = {"core": manifest(publish=False)}
        found = check.problems(["core"], manifests, INTERNAL)
        self.assertIn("carries `publish = false`", found[0])

    def test_a_dependency_uploaded_after_its_dependent_is_refused(self):
        manifests = {
            "core": manifest(),
            "actions": manifest({"core": {"workspace": True}}),
        }
        found = check.problems(["actions", "core"], manifests, INTERNAL)
        self.assertIn("uploads after it", found[0])

    def test_dev_dependencies_do_not_count(self):
        manifests = {"core": manifest(dev={"config": {"workspace": True}})}
        self.assertEqual(check.problems(["core"], manifests, INTERNAL), [])

    def test_external_workspace_deps_do_not_count(self):
        manifests = {"core": manifest({"serde": {"workspace": True}})}
        self.assertEqual(check.problems(["core"], manifests, INTERNAL), [])

    def test_the_loop_is_read_from_the_publish_job(self):
        text = (
            "jobs:\n  publish_npm:\n    run: for crate in wrong; do\n"
            "  publish_crates:\n    steps:\n"
            "          for crate in core config actions; do\n"
        )
        self.assertEqual(check.publish_list(text), ["core", "config", "actions"])

    def test_the_real_release_passes(self):
        self.assertEqual(check.main(), 0)


if __name__ == "__main__":
    unittest.main()
