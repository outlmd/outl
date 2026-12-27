#!/usr/bin/env python3
"""Upload a signed Android app bundle to Google Play and put it on a track.

Driven by the `ship_play` job of `.github/workflows/release.yml`, which
hands it the AAB that `build_android` signed. It runs one Play "edit":
open it, upload the bundle (and the R8 mapping), point a track at the
versionCode, commit. Nothing is visible in the Console until the commit,
so any failure before it deletes the edit and leaves the app untouched.

A rerun of the same workflow run converges. `versionCode` is the run
number, so Play already holds the bundle and would refuse a second copy;
the upload is skipped and the track is still written and committed.

Env vars:

    PLAY_ACCESS_TOKEN     OAuth token with the androidpublisher scope
                          (required unless --dry-run)
    PLAY_PACKAGE_NAME     optional, defaults to app.outl.mobile_app
    PLAY_GA_TRACK         optional, track for a stable release,
                          defaults to alpha (closed testing)
    PLAY_BETA_TRACK       optional, testing track for a prerelease
                          (internal, alpha or beta), defaults to internal
    PLAY_RELEASE_STATUS   optional, draft (default) or completed

A prerelease goes to PLAY_BETA_TRACK and production is refused there. A
release on the production track is always a draft: promoting it to users
is a human click in the Console.

Flags:

    --aab PATH            the signed app bundle (required)
    --mapping PATH        R8 mapping.txt; a missing file is a warning
    --version-code INT    versionCode inside the bundle (required)
    --version-name STR    release name shown in the Console (required)
    --prerelease BOOL     true or false (required)
    --notes-file PATH     release notes override; without it they come
                          from the commit subjects since the previous tag
    --dry-run             no network and no token; print the plan

Exit codes:

    0  success, including a bundle that was already uploaded
    1  API or upload failure
    2  usage or configuration error
"""

from __future__ import annotations

import argparse
import http.client
import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable
from typing import Any

API_HOST = "https://androidpublisher.googleapis.com"
DEFAULT_PACKAGE = "app.outl.mobile_app"
DEFAULT_GA_TRACK = "alpha"
DEFAULT_BETA_TRACK = "internal"
BETA_TRACKS = ("internal", "alpha", "beta")
RELEASE_STATUSES = ("draft", "completed")
NOTES_MAX = 500  # Play's limit per language, in Unicode characters.
NOTES_LOCALE = "en-US"
FALLBACK_NOTES = "Bug fixes and improvements."
TIMEOUT_S = 120
UPLOAD_TIMEOUT_S = 600
ATTEMPTS = 5

SUBJECT_RE = re.compile(r"^(?:feat|fix|perf)(?:\([^)]*\))?!?:\s*(.+)$")
REF_KEYWORD_RE = re.compile(
    r"[,;]?\s*\b(?:fix(?:es|ed)?|close[sd]?|resolve[sd]?|refs?|see)\s+(?:[\w.-]+/[\w.-]+)?#\d+",
    re.IGNORECASE,
)
# Set on `edits.commit`, whose default is CANCEL_IN_REVIEW_AND_SUBMIT:
# a nightly would otherwise cancel a stable release Google is reviewing
# and resubmit it, and with a beta on every push that review could keep
# restarting and never finish.
COMMIT_QUERY = "changesInReviewBehavior=ERROR_IF_IN_REVIEW"


class UsageError(Exception):
    """A bad flag or variable: exit 2, before anything touches Play."""


class ApiError(Exception):
    """A Play API call that failed for good (retries already spent)."""

    def __init__(self, message: str, status: int | None = None, attempts: int = 1, body: str = "") -> None:
        super().__init__(message)
        self.status = status
        self.attempts = attempts
        self.body = body


class InReview(Exception):
    """Play refused the commit because another release is in review."""


# --- release notes ----------------------------------------------------------


def clean_subject(subject: str) -> str | None:
    """One commit subject as a store bullet, or None if users don't care.

    Only `feat`, `fix` and `perf` describe something a user can notice.
    PR numbers, hashes and links mean nothing on a store page.
    """
    match = SUBJECT_RE.match(subject.strip())
    if not match:
        return None
    text = match.group(1)
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)  # markdown link
    text = re.sub(r"https?://\S+", "", text)
    # A parenthetical that holds a ref goes whole, keyword and all, so
    # `crash (fixes #12)` does not leave `crash (fixes` behind.
    text = re.sub(r"\([^()]*#\d+[^()]*\)", "", text)
    text = re.sub(REF_KEYWORD_RE, "", text)
    text = re.sub(r"(?:[\w.-]+/[\w.-]+)?#\d+", "", text)
    # A hash needs both a digit and a letter, so words and years survive.
    text = re.sub(r"\b(?=[0-9a-f]*\d)(?=[0-9a-f]*[a-f])[0-9a-f]{7,40}\b", "", text)
    text = re.sub(r"\([\s,]*\)", "", text)
    text = " ".join(text.split()).rstrip(" ,:;-")
    if not text:
        return None
    # Only a plain lowercase word is capitalized: `iOS` and `outl://`
    # are names, and `IOS` or `Outl://` would be wrong on the store page.
    if re.match(r"[a-z]+(?:\s|$)", text):
        text = text[0].upper() + text[1:]
    return text


def truncate_notes(notes: str, limit: int = NOTES_MAX) -> str:
    """Cut at a line end, so the store never shows half a sentence.

    A single line longer than the limit has no line end to cut at, and
    is cut mid-line rather than dropped.
    """
    if len(notes) <= limit:
        return notes
    # One past the limit, so a newline right at the boundary counts.
    end = notes.rfind("\n", 0, limit + 1)
    return notes[: end if end > 0 else limit].rstrip()


def build_notes(subjects: list[str]) -> str:
    bullets = [f"- {text}" for text in map(clean_subject, subjects) if text]
    return truncate_notes("\n".join(bullets)) if bullets else FALLBACK_NOTES


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout.strip()


def commit_subjects(prerelease: bool) -> list[str]:
    """Subjects since the previous tag, starting the search at HEAD^.

    HEAD^ because HEAD usually carries the tag being released. A stable
    release skips prerelease tags: its users never saw those builds, so
    its notes cover everything since the last stable one.
    """
    describe = ["describe", "--tags", "--abbrev=0", "--match", "v*"]
    if not prerelease:
        describe += ["--exclude", "*-*"]
    try:
        previous = git(*describe, "HEAD^")
        return git("log", "--format=%s", f"{previous}..HEAD").splitlines()
    except (OSError, subprocess.CalledProcessError) as error:
        # Notes are decoration; they never block a release.
        detail = getattr(error, "stderr", None) or str(error)
        print(f"::warning::no commit range for release notes: {one_line(detail)}")
        return []


# --- configuration ----------------------------------------------------------


def release_status(raw: str | None) -> str:
    status = raw or "draft"
    if status not in RELEASE_STATUSES:
        allowed = ", ".join(RELEASE_STATUSES)
        raise UsageError(f"PLAY_RELEASE_STATUS={status!r} is not one of: {allowed}")
    return status


def choose_track(
    prerelease: bool, ga_track: str | None, status: str, beta_track: str | None = None
) -> tuple[str, str]:
    """Where a release goes, and in which state."""
    if prerelease:
        track = beta_track or DEFAULT_BETA_TRACK
        # A nightly must never reach production users.
        if track not in BETA_TRACKS:
            allowed = ", ".join(BETA_TRACKS)
            raise UsageError(f"PLAY_BETA_TRACK={track!r} is not one of: {allowed}")
        return track, status
    track = ga_track or DEFAULT_GA_TRACK
    # CI never puts a build in front of production users on its own.
    return track, "draft" if track == "production" else status


# --- HTTP -------------------------------------------------------------------


def one_line(text: str) -> str:
    """A GitHub annotation ends at the first newline, so flatten bodies."""
    return " ".join(text.split())


class PlayClient:
    """The few `androidpublisher` calls this script makes.

    `opener` and `sleep` are parameters so the tests can stand in for the
    network and skip the backoff.
    """

    def __init__(
        self,
        token: str,
        package: str,
        *,
        opener: Callable[..., Any] = urllib.request.urlopen,
        sleep: Callable[[float], None] = time.sleep,
    ) -> None:
        self._token = token
        self._opener = opener
        self._sleep = sleep
        app = f"/androidpublisher/v3/applications/{urllib.parse.quote(package, safe='')}"
        self._api = f"{API_HOST}{app}"
        self._upload = f"{API_HOST}/upload{app}"

    def _request(
        self,
        method: str,
        url: str,
        *,
        body: dict[str, Any] | None = None,
        path: str | None = None,
    ) -> dict[str, Any]:
        """One call, retried only when trying again can help.

        429, 5xx and a broken connection are transient. Any other status
        is Play refusing the request, and repeating it changes nothing.
        `path` streams a file from disk, reopened on every attempt.
        """
        attempt = 0
        while True:
            attempt += 1
            headers = {"Authorization": f"Bearer {self._token}"}
            data: Any = None
            stream = None
            try:
                if path is not None:
                    stream = open(path, "rb")  # noqa: SIM115, closed in `finally`
                    data = stream
                    headers["Content-Type"] = "application/octet-stream"
                    headers["Content-Length"] = str(os.fstat(stream.fileno()).st_size)
                elif body is not None:
                    data = json.dumps(body).encode()
                    headers["Content-Type"] = "application/json"
                request = urllib.request.Request(url, data=data, headers=headers, method=method)
                timeout = UPLOAD_TIMEOUT_S if path is not None else TIMEOUT_S
                with self._opener(request, timeout=timeout) as response:
                    raw = response.read()
                # `edits.delete` answers with an empty body.
                return json.loads(raw) if raw.strip() else {}
            except urllib.error.HTTPError as error:
                status: int | None = error.code
                detail = error.read().decode("utf-8", "replace")
                retriable = error.code == 429 or error.code >= 500
            except (urllib.error.URLError, http.client.HTTPException, TimeoutError, ConnectionError) as error:
                status, detail, retriable = None, str(error), True
            finally:
                if stream is not None:
                    stream.close()

            if self._token:
                detail = detail.replace(self._token, "***")
            message = f"{method} {url} -> {status or 'network error'}: {one_line(detail)}"
            if not retriable or attempt >= ATTEMPTS:
                raise ApiError(message, status, attempt, detail)
            print(f"::warning::{message}; retrying ({attempt}/{ATTEMPTS - 1})")
            self._sleep(2**attempt)

    def insert_edit(self) -> str:
        return self._request("POST", f"{self._api}/edits", body={})["id"]

    def bundle_version_codes(self, edit: str) -> set[int]:
        listing = self._request("GET", f"{self._api}/edits/{edit}/bundles")
        return {int(bundle["versionCode"]) for bundle in listing.get("bundles", [])}

    def upload_bundle(self, edit: str, path: str) -> int:
        url = f"{self._upload}/edits/{edit}/bundles?uploadType=media"
        return int(self._request("POST", url, path=path)["versionCode"])

    def upload_mapping(self, edit: str, version_code: int, path: str) -> None:
        # `apks/` is the only path the API has, for bundles too.
        url = f"{self._upload}/edits/{edit}/apks/{version_code}/deobfuscationFiles/proguard?uploadType=media"
        self._request("POST", url, path=path)

    def update_track(self, edit: str, track: str, release: dict[str, Any]) -> None:
        url = f"{self._api}/edits/{edit}/tracks/{urllib.parse.quote(track, safe='')}"
        self._request("PUT", url, body={"track": track, "releases": [release]})

    def commit_edit(self, edit: str) -> None:
        try:
            self._request("POST", f"{self._api}/edits/{edit}:commit?{COMMIT_QUERY}")
        except ApiError as error:
            if is_in_review(error):
                raise InReview(str(error)) from error
            if error.attempts > 1:
                # The attempt whose answer never arrived may have landed.
                raise ApiError(
                    f"{error} (an earlier attempt may have committed: check the Console before re-running)",
                    error.status,
                    error.attempts,
                    error.body,
                ) from error
            raise

    def delete_edit(self, edit: str) -> None:
        self._request("DELETE", f"{self._api}/edits/{edit}")


def is_in_review(error: ApiError) -> bool:
    """The refusal ERROR_IF_IN_REVIEW asks for.

    The API documents the behaviour, not the error text, so this reads
    the body, never the message: the message carries the URL, and the
    URL spells `changesInReviewBehavior`. `changesNotSentForReview`
    names a different refusal (the app has changes that need a manual
    submit) and is a real failure.
    """
    text = error.body.lower()
    return error.status == 400 and "review" in text and "changesnotsentforreview" not in text


# --- the edit ---------------------------------------------------------------


def upload_once(client: PlayClient, edit: str, aab: str, version_code: int) -> bool:
    """Upload the bundle unless Play has it. True when the upload was skipped."""
    if version_code in client.bundle_version_codes(edit):
        print(f"::notice::versionCode {version_code} is already on Play; skipping the upload")
        return True
    try:
        uploaded = client.upload_bundle(edit, aab)
    except ApiError as error:
        # A retry after a dropped connection can be told the code "has
        # already been used" by the attempt that did arrive.
        if error.status == 403 and version_code in client.bundle_version_codes(edit):
            print(f"::notice::versionCode {version_code} arrived on an earlier attempt")
            return False
        raise
    if uploaded != version_code:
        raise ApiError(f"the bundle carries versionCode {uploaded}, expected {version_code}")
    return False


def publish(
    client: PlayClient,
    *,
    aab: str,
    mapping: str | None,
    version_code: int,
    version_name: str,
    track: str,
    status: str,
    notes: str,
) -> bool:
    """Run one edit end to end. True when the bundle upload was skipped."""
    edit = client.insert_edit()
    try:
        skipped = upload_once(client, edit, aab, version_code)
        if mapping is not None:
            try:
                client.upload_mapping(edit, version_code, mapping)
            except (ApiError, OSError) as error:
                # Without it Play shows obfuscated stack traces, which is
                # worse than readable ones and better than no release.
                print(f"::warning::mapping upload failed: {error}")
        release = {
            "name": version_name,
            "versionCodes": [str(version_code)],
            "status": status,
            "releaseNotes": [{"language": NOTES_LOCALE, "text": notes}],
        }
        client.update_track(edit, track, release)
        client.commit_edit(edit)
    except BaseException:
        try:
            client.delete_edit(edit)
        except (ApiError, OSError) as error:
            # An abandoned edit expires on its own; report the real error.
            print(f"::warning::could not delete edit {edit}: {error}")
        raise
    return skipped


def write_summary(track: str, status: str, version_code: int, skipped: bool) -> None:
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if not path:
        return
    upload = "skipped, already on Play" if skipped else "uploaded"
    try:
        with open(path, "a", encoding="utf-8") as summary:
            summary.write(
                "### Google Play\n\n"
                f"- track: `{track}`\n"
                f"- status: `{status}`\n"
                f"- versionCode: `{version_code}`\n"
                f"- bundle: {upload}\n"
            )
    except OSError as error:
        # The release is committed; a summary must not turn it red.
        print(f"::warning::could not write the step summary: {error}")


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Upload an app bundle to Google Play.")
    parser.add_argument("--aab", required=True)
    parser.add_argument("--mapping")
    parser.add_argument("--version-code", required=True, type=int)
    parser.add_argument("--version-name", required=True)
    parser.add_argument("--prerelease", required=True, choices=("true", "false"))
    parser.add_argument("--notes-file")
    parser.add_argument("--dry-run", action="store_true")
    return parser.parse_args(argv)


def run(args: argparse.Namespace) -> int:
    prerelease = args.prerelease == "true"
    package = os.environ.get("PLAY_PACKAGE_NAME") or DEFAULT_PACKAGE
    status = release_status(os.environ.get("PLAY_RELEASE_STATUS"))
    ga_track = os.environ.get("PLAY_GA_TRACK")
    track, status = choose_track(prerelease, ga_track, status, os.environ.get("PLAY_BETA_TRACK"))
    token = os.environ.get("PLAY_ACCESS_TOKEN", "").strip()
    if any(ch.isspace() or not ch.isprintable() for ch in token):
        # http.client would echo the whole header in its ValueError.
        raise UsageError("PLAY_ACCESS_TOKEN holds whitespace or control characters")

    if args.version_code < 1:
        raise UsageError("--version-code must be a positive integer")
    if not os.path.exists(args.aab):
        raise UsageError(f"no app bundle at {args.aab}")
    if not token and not args.dry_run:
        raise UsageError("missing env var PLAY_ACCESS_TOKEN")

    if args.notes_file:
        try:
            with open(args.notes_file, encoding="utf-8") as handle:
                notes = truncate_notes(handle.read().strip()) or FALLBACK_NOTES
        except OSError as error:
            raise UsageError(f"cannot read --notes-file: {error}") from error
    else:
        notes = build_notes(commit_subjects(prerelease))

    mapping = args.mapping
    if mapping and not os.path.isfile(mapping):
        print(f"::warning::no mapping file at {mapping}; skipping it")
        mapping = None

    if args.dry_run:
        print("::notice::[dry-run] nothing is sent to Google Play")
        plan = {
            "package": package,
            "aab": args.aab,
            "mapping": mapping,
            "track": track,
            "versionName": args.version_name,
            "versionCode": args.version_code,
            "status": status,
            "releaseNotes": notes,
        }
        print(json.dumps(plan, indent=2))
        return 0

    try:
        skipped = publish(
            PlayClient(token, package),
            aab=args.aab,
            mapping=mapping,
            version_code=args.version_code,
            version_name=args.version_name,
            track=track,
            status=status,
            notes=notes,
        )
    except InReview as error:
        if prerelease:
            # The nightly waits for the review; the next push carries it.
            print(f"::warning::another release is in review on Play, so this beta was not committed: {error}")
            write_summary(track, "not committed, a release is in review", args.version_code, False)
            return 0
        sys.stderr.write(f"::error::another release is in review on Play; re-run when it is decided: {error}\n")
        return 1
    except (ApiError, OSError, ValueError, KeyError) as error:
        message = str(error).replace(token, "***") if token else str(error)
        sys.stderr.write(f"::error::{type(error).__name__}: {message}\n")
        return 1

    print(f"::notice::versionCode {args.version_code} committed to the {track} track ({status})")
    write_summary(track, status, args.version_code, skipped)
    return 0


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    try:
        return run(args)
    except UsageError as error:
        sys.stderr.write(f"::error::{error}\n")
        return 2


if __name__ == "__main__":
    sys.exit(main())
