#!/usr/bin/env python3
"""Tests for `.github/scripts/play_upload.py`.

The script only runs for real on a release, after the GitHub assets are
already out, against an API nobody can rehearse. What can be pinned here
is everything that decides what Play receives: where a build goes and in
which state, what the notes say, that a rerun does not upload twice, and
that a failure leaves no half-made edit behind.

The network is replaced below `PlayClient`, at the `urlopen` it calls, so
the URLs, the retry rule and the error reporting are the real ones.

Run: python3 scripts/tests/test_play_upload.py
"""

import contextlib
import importlib.util
import io
import json
import os
import shutil
import tempfile
import unittest
import urllib.error
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
SCRIPT = os.path.join(ROOT, ".github", "scripts", "play_upload.py")

spec = importlib.util.spec_from_file_location("play_upload", SCRIPT)
play = importlib.util.module_from_spec(spec)
spec.loader.exec_module(play)

TOKEN = "secret-token-value"


class FakePlay:
    """Stands in for `urlopen`: records calls, answers like the API.

    `failures` maps an operation name to the errors it raises, one per
    call, before it starts succeeding. An int is an HTTP status, and a
    `(status, body)` pair answers that status with that body.
    """

    def __init__(self, existing=(), failures=None):
        self.existing = list(existing)
        self.failures = {key: list(value) for key, value in (failures or {}).items()}
        self.calls = []
        self.bodies = {}
        self.urls = {}

    @staticmethod
    def operation(method, url):
        if method == "DELETE":
            return "delete"
        if ":commit" in url:
            return "commit"
        if "deobfuscationFiles" in url:
            return "mapping"
        if "/tracks/" in url:
            return "track"
        if "/bundles" in url:
            return "upload" if method == "POST" else "list"
        return "insert"

    def __call__(self, request, timeout):
        name = self.operation(request.get_method(), request.full_url)
        self.calls.append(name)
        self.urls[name] = request.full_url
        if hasattr(request.data, "read"):
            request.data.read()
        elif request.data:
            self.bodies[name] = json.loads(request.data)
        if self.failures.get(name):
            failure = self.failures[name].pop(0)
            if isinstance(failure, int):
                failure = (failure, f'{{"error":\n "refused {TOKEN}"}}')
            if isinstance(failure, tuple):
                status, text = failure
                raise urllib.error.HTTPError(request.full_url, status, "no", {}, io.BytesIO(text.encode()))
            raise failure
        answer = {
            "insert": {"id": "edit-1"},
            "list": {"bundles": [{"versionCode": code} for code in self.existing]},
            "upload": {"versionCode": 7},
        }.get(name)
        return io.BytesIO(json.dumps(answer).encode() if answer else b"")


class Notes(unittest.TestCase):
    def test_keeps_only_what_a_user_notices_and_drops_references(self):
        notes = play.build_notes(
            [
                "feat(mobile)!: add swipe to indent (#771)",
                "fix: keep the caret, see https://example.com/x (#12) (#13)",
                "perf(core): replay faster since 54b4bc73",
                "docs: explain sync",
                "ci: sign the apk",
                "refactor(md): split parser",
                "feat: [link refs](https://example.com) in values",
                "not a conventional subject",
            ]
        )
        self.assertEqual(
            notes.splitlines(),
            [
                "- Add swipe to indent",
                "- Keep the caret, see",
                "- Replay faster since",
                "- Link refs in values",
            ],
        )

    def test_refs_with_a_keyword_go_whole(self):
        self.assertEqual(play.clean_subject("fix: crash (fixes #12)"), "Crash")
        self.assertEqual(play.clean_subject("fix: crash (closes outlmd/outl#12)"), "Crash")
        self.assertEqual(play.clean_subject("fix: a crash, fixes #3"), "A crash")
        self.assertEqual(play.clean_subject("fix: crash on open (#7, #8)"), "Crash on open")

    def test_names_keep_their_case(self):
        self.assertEqual(play.clean_subject("feat: iOS support"), "iOS support")
        self.assertEqual(play.clean_subject("feat(mobile): outl://capture opens"), "outl://capture opens")
        self.assertEqual(play.clean_subject("feat: `[[` completion"), "`[[` completion")
        self.assertEqual(play.clean_subject("feat: wrap selections"), "Wrap selections")

    def test_nothing_to_report_falls_back(self):
        self.assertEqual(play.build_notes([]), "Bug fixes and improvements.")
        self.assertEqual(play.build_notes(["chore: bump", "fix: (#1)"]), "Bug fixes and improvements.")

    def test_truncates_at_a_line_end_within_the_limit(self):
        notes = play.build_notes([f"feat: change number {i} {'x' * 40}" for i in range(20)])
        self.assertLessEqual(len(notes), 500)
        for line in notes.splitlines():
            self.assertTrue(line.endswith("x" * 40), line)

    def test_a_line_ending_exactly_at_the_limit_is_kept(self):
        self.assertEqual(play.truncate_notes("abc\ndef\nghi", 7), "abc\ndef")
        self.assertEqual(play.truncate_notes("abc\ndef", 6), "abc")

    def test_one_oversized_line_is_cut_not_dropped(self):
        self.assertEqual(play.truncate_notes("a" * 600), "a" * 500)

    def test_previous_tag_depends_on_the_kind_of_release(self):
        for prerelease, excluded in ((True, False), (False, True)):
            with mock.patch.object(play, "git", side_effect=["v1.0.0", "fix: a\nfix: b"]) as git:
                self.assertEqual(play.commit_subjects(prerelease), ["fix: a", "fix: b"])
            describe = git.call_args_list[0].args
            self.assertEqual("--exclude" in describe, excluded)
            self.assertEqual(describe[-1], "HEAD^")
            self.assertEqual(git.call_args_list[1].args[-1], "v1.0.0..HEAD")


class TrackAndStatus(unittest.TestCase):
    def test_prerelease_goes_to_internal_with_the_asked_status(self):
        self.assertEqual(play.choose_track(True, "production", "completed"), ("internal", "completed"))

    def test_prerelease_goes_to_the_beta_track(self):
        self.assertEqual(play.choose_track(True, None, "draft", ""), ("internal", "draft"))
        self.assertEqual(play.choose_track(True, None, "completed", "alpha"), ("alpha", "completed"))
        self.assertEqual(play.choose_track(True, None, "completed", "beta"), ("beta", "completed"))

    def test_the_beta_track_must_be_a_testing_track(self):
        for track in ("production", "nightly"):
            with self.assertRaises(play.UsageError):
                play.choose_track(True, None, "draft", track)

    def test_stable_goes_to_the_ga_track(self):
        self.assertEqual(play.choose_track(False, "", "draft"), ("alpha", "draft"))
        self.assertEqual(play.choose_track(False, "beta", "completed"), ("beta", "completed"))

    def test_production_is_always_a_draft(self):
        self.assertEqual(play.choose_track(False, "production", "completed"), ("production", "draft"))

    def test_status_is_validated(self):
        self.assertEqual(play.release_status(""), "draft")
        self.assertEqual(play.release_status(None), "draft")
        self.assertEqual(play.release_status("completed"), "completed")
        with self.assertRaises(play.UsageError):
            play.release_status("inProgress")


class Edit(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.dir)
        self.aab = os.path.join(self.dir, "app.aab")
        self.mapping = os.path.join(self.dir, "mapping.txt")
        for path in (self.aab, self.mapping):
            with open(path, "wb") as handle:
                handle.write(b"bytes")
        self.summary = os.path.join(self.dir, "summary.md")

    def run_main(self, fake, *, env=None, extra=(), prerelease="false"):
        client = play.PlayClient
        environment = {"PLAY_ACCESS_TOKEN": TOKEN, "GITHUB_STEP_SUMMARY": self.summary, **(env or {})}
        argv = ["--aab", self.aab, "--mapping", self.mapping, "--version-code", "7"]
        argv += ["--version-name", "1.2.3", "--prerelease", prerelease, *extra]
        out, err = io.StringIO(), io.StringIO()

        def build(token, package):
            return client(token, package, opener=fake, sleep=lambda _: None)

        with (
            mock.patch.dict(os.environ, environment, clear=True),
            mock.patch.object(play, "PlayClient", build),
            mock.patch.object(play, "commit_subjects", return_value=["fix: a bug"]),
            contextlib.redirect_stdout(out),
            contextlib.redirect_stderr(err),
        ):
            code = play.main(argv)
        return code, out.getvalue() + err.getvalue()

    def read_summary(self):
        with open(self.summary, encoding="utf-8") as handle:
            return handle.read()

    def test_uploads_and_commits(self):
        fake = FakePlay()
        code, output = self.run_main(fake)
        self.assertEqual(code, 0, output)
        self.assertEqual(fake.calls, ["insert", "list", "upload", "mapping", "track", "commit"])
        self.assertEqual(
            fake.bodies["track"],
            {
                "track": "alpha",
                "releases": [
                    {
                        "name": "1.2.3",
                        "versionCodes": ["7"],
                        "status": "draft",
                        "releaseNotes": [{"language": "en-US", "text": "- A bug"}],
                    }
                ],
            },
        )
        self.assertIn("bundle: uploaded", self.read_summary())
        # The default would cancel a review in progress and resubmit it.
        self.assertTrue(fake.urls["commit"].endswith(":commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW"))

    def test_existing_version_code_skips_the_upload_and_still_commits(self):
        fake = FakePlay(existing=[7])
        code, output = self.run_main(fake)
        self.assertEqual(code, 0, output)
        self.assertNotIn("upload", fake.calls)
        self.assertEqual(fake.calls[-2:], ["track", "commit"])
        self.assertIn("skipped", self.read_summary())

    def test_failure_deletes_the_edit_and_hides_the_token(self):
        for operation in ("upload", "track", "commit"):
            fake = FakePlay(failures={operation: [400]})
            code, output = self.run_main(fake)
            self.assertEqual(code, 1, operation)
            self.assertEqual(fake.calls[-1], "delete", operation)
            self.assertEqual(fake.calls.count(operation), 1, "a 400 is not retried")
            self.assertIn('400: {"error": "refused ***"}', output)
            self.assertNotIn(TOKEN, output)

    def test_a_release_in_review_holds_a_beta_and_fails_a_stable_one(self):
        in_review = (400, '{"error": {"message": "Changes are currently in review."}}')
        for prerelease, expected in (("true", 0), ("false", 1)):
            fake = FakePlay(failures={"commit": [in_review]})
            code, output = self.run_main(fake, prerelease=prerelease)
            self.assertEqual(code, expected, output)
            self.assertEqual(fake.calls[-1], "delete")
            self.assertIn("in review", output)

    def test_changes_not_sent_for_review_is_a_failure_even_for_a_beta(self):
        message = (
            "Changes cannot be sent for review automatically. "
            "Please set the query parameter changesNotSentForReview to true."
        )
        refusal = (400, json.dumps({"error": {"message": message}}))
        fake = FakePlay(failures={"commit": [refusal]})
        code, output = self.run_main(fake, prerelease="true")
        self.assertEqual(code, 1, output)

    def test_a_commit_retried_after_a_lost_answer_says_it_may_have_landed(self):
        fake = FakePlay(failures={"commit": [TimeoutError("lost"), 400]})
        code, output = self.run_main(fake)
        self.assertEqual(code, 1, output)
        self.assertIn("may have committed", output)

    def test_a_token_with_control_characters_is_refused_without_echoing_it(self):
        fake = FakePlay()
        code, output = self.run_main(fake, env={"PLAY_ACCESS_TOKEN": f"{TOKEN}\rmore"})
        self.assertEqual(code, 2)
        self.assertEqual(fake.calls, [])
        self.assertNotIn(TOKEN, output)

    def test_surrounding_whitespace_on_the_token_is_dropped(self):
        fake = FakePlay()
        code, output = self.run_main(fake, env={"PLAY_ACCESS_TOKEN": f"  {TOKEN}\n"})
        self.assertEqual(code, 0, output)

    def test_transient_errors_are_retried(self):
        fake = FakePlay(failures={"upload": [503, 429, urllib.error.URLError("reset")]})
        code, output = self.run_main(fake)
        self.assertEqual(code, 0, output)
        self.assertEqual(fake.calls.count("upload"), 4)

    def test_retries_run_out(self):
        fake = FakePlay(failures={"upload": [500] * 10})
        code, _ = self.run_main(fake)
        self.assertEqual(code, 1)
        self.assertEqual(fake.calls.count("upload"), play.ATTEMPTS)
        self.assertEqual(fake.calls[-1], "delete")

    def test_used_version_code_after_a_lost_response_converges(self):
        fake = FakePlay(failures={"upload": [TimeoutError("lost"), 403]})
        # The first attempt arrived, so the second listing shows it.
        original = FakePlay.__call__

        def arrive(request, timeout):
            if FakePlay.operation(request.get_method(), request.full_url) == "upload":
                fake.existing = [7]
            return original(fake, request, timeout)

        code, output = self.run_main(arrive)
        self.assertEqual(code, 0, output)
        self.assertEqual(fake.calls[-1], "commit")

    def test_mapping_failure_is_only_a_warning(self):
        fake = FakePlay(failures={"mapping": [400]})
        code, output = self.run_main(fake)
        self.assertEqual(code, 0, output)
        self.assertIn("::warning::mapping upload failed", output)
        self.assertEqual(fake.calls[-1], "commit")

    def test_missing_mapping_is_only_a_warning(self):
        os.remove(self.mapping)
        fake = FakePlay()
        code, output = self.run_main(fake)
        self.assertEqual(code, 0, output)
        self.assertNotIn("mapping", fake.calls)
        self.assertIn("::warning::no mapping file", output)

    def test_a_beta_goes_to_internal_by_default(self):
        fake = FakePlay()
        code, output = self.run_main(fake, prerelease="true")
        self.assertEqual(code, 0, output)
        self.assertEqual(fake.bodies["track"]["track"], "internal")

    def test_a_beta_goes_to_the_configured_beta_track(self):
        fake = FakePlay()
        code, output = self.run_main(fake, env={"PLAY_BETA_TRACK": "alpha"}, prerelease="true")
        self.assertEqual(code, 0, output)
        self.assertEqual(fake.bodies["track"]["track"], "alpha")

    def test_a_stable_release_ignores_the_beta_track(self):
        for beta_track in ("internal", "production"):
            fake = FakePlay()
            code, output = self.run_main(fake, env={"PLAY_BETA_TRACK": beta_track})
            self.assertEqual(code, 0, output)
            self.assertEqual(fake.bodies["track"]["track"], "alpha")

    def test_a_beta_never_reaches_production(self):
        fake = FakePlay()
        code, output = self.run_main(fake, env={"PLAY_BETA_TRACK": "production"}, prerelease="true")
        self.assertEqual(code, 2, output)
        self.assertEqual(fake.calls, [])

    def test_invalid_status_is_a_config_error_before_any_call(self):
        fake = FakePlay()
        code, _ = self.run_main(fake, env={"PLAY_RELEASE_STATUS": "halted"})
        self.assertEqual(code, 2)
        self.assertEqual(fake.calls, [])

    def test_missing_token_is_a_config_error(self):
        fake = FakePlay()
        code, _ = self.run_main(fake, env={"PLAY_ACCESS_TOKEN": ""})
        self.assertEqual(code, 2)
        self.assertEqual(fake.calls, [])

    def test_dry_run_needs_no_token_and_calls_nothing(self):
        fake = FakePlay()
        code, output = self.run_main(fake, env={"PLAY_ACCESS_TOKEN": ""}, extra=["--dry-run"])
        self.assertEqual(code, 0, output)
        self.assertEqual(fake.calls, [])
        self.assertIn('"track": "alpha"', output)


if __name__ == "__main__":
    unittest.main()
