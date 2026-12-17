# Homebrew tap

Install and update outl on macOS and Linux with Homebrew.
The tap is the `outlmd/outl` repo itself, with no separate `homebrew-outl` repo.

## In short

```bash
brew tap outlmd/outl https://github.com/outlmd/outl
brew trust outlmd/outl                       # one-time, Homebrew requires it for third-party taps
brew install outl                            # the CLI, TUI and MCP server: one `outl` binary
brew install --cask outl-desktop             # macOS only: the desktop app
outl --version                               # check it worked
outl init ~/notes                            # then follow the quick start
```

| You want | Command |
|---|---|
| Update | `brew update && brew upgrade outl` (and `--cask outl-desktop` for the app) |
| See if an update exists | `brew outdated` |
| Uninstall the CLI | `brew uninstall outl` |
| Uninstall the app | `brew uninstall --cask outl-desktop` |
| Forget the tap | `brew untap outlmd/outl` |

**Uninstalling never touches your notes.**
Your workspace folder, and the device settings under `~/.config/outl/`, stay where they are, so a reinstall picks up exactly where you left off.
Delete those folders yourself if you want them gone.

New to the command line client? [Quick start](cli-quickstart.md).
Something failed during install? [Troubleshooting](#troubleshooting) at the bottom of this page.

## What the tap offers

| Path | What it ships |
|---|---|
| [`/Formula/outl.rb`](../Formula/outl.rb) | The stable CLI / TUI, pinned to the latest GA release (`vX.Y.Z` tag) and bumped by `update_tap`. |
| [`/Casks/outl-desktop.rb`](../Casks/outl-desktop.rb) | The stable **desktop app** (.dmg), bumped on the same GA releases. |
| [`/Formula/outl-beta.rb`](../Formula/outl-beta.rb) | Beta CLI / TUI, cut nightly (06:00 UTC) on the nights `main` moved. |
| [`/Casks/outl-desktop-beta.rb`](../Casks/outl-desktop-beta.rb) | Beta **desktop app** (.dmg), cut on the same schedule. |

Stable is the default recommendation.
Beta is the secondary option for people who want what `main` has today.

### Stable 0.14.0 has no bottle

A formula without a `bottle` block counts as "build from source" to Homebrew: `pour_bottle?` is false, and on macOS `fatal_build_from_source_checks` runs its developer tools checks before the install starts.
On a Mac whose Xcode or Command Line Tools trail the running macOS, `brew install outl` then fails with `Your Xcode ... is too outdated`, even though outl only unpacks a prebuilt binary.

`outl` 0.14.0 ships without bottles for a reason that cannot be fixed after the fact.
Homebrew derives the bottle filename from the formula name (`outl-<version>.<tag>.bottle.tar.gz`) and expects the keg directory inside to match (`outl/<version>/bin/outl`).
The bottles on v0.14.0 are the `outl-beta-*` ones, which a formula named `outl` cannot pour, and v0.14.0 is an immutable release, so no new asset can be added to it.
So `Formula/outl.rb` installs the prebuilt tarball through its `url` / `sha256` lines and has no `bottle do` block.

From the next GA release on, the build job stages `outl-<version>.<tag>.bottle.tar.gz` (with a `.sha256` sidecar) for the same four bottle tags, and `update_tap` adds the `bottle do` block to `Formula/outl.rb` once those assets are on the release.
The block is only added after every stable bottle digest is confirmed present, so a formula never points at a bottle that is not there.
Until then, if the install fails on the developer tools check, update Xcode / the Command Line Tools, or use `brew install outl-beta`, which has bottles.

Need a build right now instead of waiting for the night?
The release workflow can be started by hand from the repo's Actions tab, and the new beta shows up in the tap when it finishes.

## Install the CLI / TUI

```bash
brew tap outlmd/outl https://github.com/outlmd/outl
brew trust outlmd/outl    # one-time: required for third-party taps
brew install outl          # stable channel: semver tags only
# brew install outl-beta   # beta channel: cut nightly from main
```

The custom-URL form (`brew tap <name> <url>`) tells Homebrew to use this repo as the tap directly, without the usual `homebrew-<name>` naming convention.

Four platforms are covered, one pre-built binary each: macOS `arm64` and `x86_64`, Linux `x86_64` and `arm64`.
ARM64 Linux has been a Tier 1 Homebrew platform since 5.0.0, and the binary is built on a native ARM runner rather than emulated.
The Linux binaries are built on Ubuntu 22.04, so they need glibc 2.35 or newer — the same floor Homebrew's own Linux bottles carry.

> **Tapped `avelino/outl` before?** The repo moved to the `outlmd` org, and a tap name is not a redirect — Homebrew keeps pulling from the old clone under the old name. Re-tap once:
>
> ```bash
> brew untap avelino/outl
> brew tap outlmd/outl https://github.com/outlmd/outl
> brew trust outlmd/outl
> ```
>
> Installed formulae keep working until the next `brew upgrade`; `brew untap` does not uninstall anything.

> `brew trust` is required since Homebrew 4.x for any tap outside `homebrew-core` / `homebrew-cask`. Without it, `brew install` fails with `Refusing to load formula outlmd/outl/outl-beta from untrusted tap`. The trust is per-tap (not per-formula) and one-time; subsequent installs / upgrades don't ask again.
>
> If `brew trust` itself errors with `Refusing to write insecure trust store: target directory ... is not owned by the current user`, your `~/.config/homebrew` is a symlink to a read-only path (common on Nix-managed dotfiles). Replace the symlink with a writable directory before re-running.

> Why `outl-beta` and not `outl@beta`? Homebrew's `Formulary.class_s` only converts `@<digits>` into a valid Ruby class name (`python@3.12` → `PythonAT312`). A non-numeric channel like `outl@beta` would generate the invalid class `Outl@beta`, so the dash form is the only one that works for an alphabetic channel.

`outl` and `outl-beta` install the same `outl` binary and conflict by design.
Switching channels:

```bash
brew unlink outl-beta && brew install outl       # to stable
brew unlink outl      && brew install outl-beta  # to beta
```

## Install the desktop app (macOS)

```bash
brew tap outlmd/outl https://github.com/outlmd/outl   # same tap as the CLI
brew trust outlmd/outl                                 # skip if already trusted for the CLI
brew install --cask outl-desktop        # stable; outl-desktop-beta is the nightly channel
```

That drops `outl.app` into `/Applications` via the **universal** dmg the release workflow builds on a single arm64 runner (`--target universal-apple-darwin` → `lipo` merge of arm64 + x86_64 into one binary).
Both Apple Silicon and Intel Macs install the same dmg.

> **Linux desktop:** Homebrew has no GUI cask on Linux, so the app ships as AppImage / `.deb` / `.rpm` assets on each [GitHub release](https://github.com/outlmd/outl/releases).
> See [Getting started → Desktop app on Linux](getting-started.md#linux).
The stable cask sits in [`/Casks/outl-desktop.rb`](../Casks/outl-desktop.rb) and is bumped alongside the CLI formula on every GA release.
The beta cask, [`/Casks/outl-desktop-beta.rb`](../Casks/outl-desktop-beta.rb), is bumped on every nightly beta.
They conflict by design, like the two formulae.

The CLI formula (`outl-beta`) and the desktop cask coexist without conflicts — the formula puts `outl` on your `PATH` (under Homebrew's prefix, `/opt/homebrew/bin` on Apple Silicon and `/usr/local/bin` on Intel Macs), the cask installs `/Applications/outl.app`.
Both point at the same workspace on disk if you configure the same path; the op log (`ops/ops-<actor>.jsonl`) reconciles edits made from either surface.

### First-launch Gatekeeper warning

The desktop dmg is **unsigned** today.
On the first launch macOS Gatekeeper refuses the app with:

> "outl.app" Not Opened
> Apple could not verify "outl.app" is free of malware that may harm your Mac or compromise your privacy.

macOS Sequoia (15) tightened Gatekeeper — the old "right-click → Open" shortcut no longer dismisses the warning by itself.
Two ways through that actually work on current macOS:

**Terminal (fastest):**

```bash
xattr -dr com.apple.quarantine /Applications/outl.app
```

This drops the quarantine attribute that Gatekeeper checks against; subsequent launches work normally.

**System Settings → Privacy & Security:**

1. Try to open `outl.app` once and dismiss the warning.
2. Open **System Settings → Privacy & Security**.
3. Scroll to the bottom — there's an entry "*outl.app was blocked from use because it is not from an identified developer*".
4. Click **Open Anyway**, then confirm with Touch ID or your password.
5. Try opening `outl.app` again — Gatekeeper now prompts for a final confirmation; click **Open**.

Signing and notarisation are not wired yet (the cask's `caveats` block reminds the user of this on every install).

### Updating

```bash
brew update
brew upgrade --cask outl-desktop
```

The `livecheck` block in the cask points Homebrew at the GitHub releases feed, so `brew outdated` knows when a new beta dmg lands.

## How updates happen

The release workflow ([`/.github/workflows/release.yml`](../.github/workflows/release.yml)) has an `update_tap` job that runs after `publish_release` succeeds, on a prerelease (beta manifests) and on a GA release (stable manifests).
It does five things:

1. Checks out `main`.
2. Downloads every `.sha256` sidecar from the GitHub release (CLI tarballs, the desktop dmg, the Windows zips).
3. Asks, per manifest, whether it may advance: **only when every asset that manifest points at is on the release.**
   A manifest carrying a new `version` and a previous release's digest is a SHA256 mismatch at install time, which is worse than one still pointing at a release that exists.
   So a release missing the Linux `aarch64` tarball leaves the formula alone (loudly, in the run summary) while the cask still moves, and the next release picks it up.
   `scripts/release_assets.py` owns which assets each manifest points at.
4. Uses `sed` to bump the version + sha lines in each file it may touch.
   A prerelease touches the beta files, a GA release touches the stable files, and neither touches the other channel's.
   File names below are the beta ones; the stable ones are `Formula/outl.rb`, `Casks/outl-desktop.rb` and `bucket/outl.json`:
   - **`Formula/outl-beta.rb`** — `version` plus four download `sha256` lines tagged `# anchor: macos-arm64`, `# anchor: macos-x64`, `# anchor: linux-x64`, `# anchor: linux-arm64`, and the four matching `# anchor: bottle-*` lines.
     The two loops in the job are keyed by those names, so a `build` matrix leg added without its anchors bumps nothing — and `git diff --quiet` only sees that *something* changed, so nothing goes red.
   - **`Casks/outl-desktop-beta.rb`** — `version` plus one `sha256` line tagged `# anchor: macos` (universal dmg, both architectures in the same file).
   - **`bucket/outl-beta.json`** — the [Scoop manifest](scoop.md), rewritten with `jq` rather than `sed`: it is JSON, so there is a parser for it and no anchors are needed.
5. Commits whatever moved back to `main` with `[skip ci]` in the message — that prevents the commit from re-triggering the release workflow itself.

The version comes from the `prepare` job, which reads `workspace.package.version` out of `Cargo.toml` and appends `-beta.<run_number>` on a prerelease (a GA tag is used as is).
On a GA release the stable formula's bottle block is inserted if it is missing (see [Stable 0.14.0 has no bottle](#stable-0140-has-no-bottle)), then filled in by the same loop as the beta one, with `outl-<version>.<tag>.bottle.tar.gz` digests.
So the only source of truth for the base version is `Cargo.toml`; nothing is hardcoded in the formula.

`Formula/outl-beta.rb` and `Casks/outl-desktop-beta.rb` were first **committed with bootstrap placeholders** (`version "0.0.0"`, zeroed SHAs), and the first beta release after each replaced them with real values.
A fork that copies the tap starts from placeholders again, and its `brew install` 404s on the download URL until its own first release runs.

`Formula/outl.rb`, `Casks/outl-desktop.rb` and `bucket/outl.json` (the stable channel) are bumped by the same job on every GA release.
The digests committed with them for 0.14.0 are zeroed placeholders until the first stable bump (or a maintainer) replaces them with the `.sha256` sidecars of the v0.14.0 assets.

## Authentication

The job uses the default `GITHUB_TOKEN` (with `contents: write` permission scoped to the job).
No PAT, no extra secret to manage.

## Troubleshooting

### Install problems

| You see | Cause | Do |
|---|---|---|
| `Refusing to load formula outlmd/outl/outl-beta from untrusted tap` | Homebrew 4.x wants a one-time trust for taps outside core. | `brew trust outlmd/outl` |
| `Your Xcode ... is too outdated` on `brew install outl` | The stable 0.14.0 formula has no bottle, so Homebrew runs its build-from-source checks. See [Stable 0.14.0 has no bottle](#stable-0140-has-no-bottle). | Update Xcode / the Command Line Tools, or `brew install outl-beta`. |
| `No available formula with the name "outl"` | The tap is not added, or is stale. | `brew tap outlmd/outl https://github.com/outlmd/outl`, then `brew update`. |
| `outl: command not found` after install | Homebrew's `bin` is not on your `PATH`. | Run `brew --prefix`, and add `<prefix>/bin` to your `PATH`. |
| `brew install` pulls an old version | Homebrew caches tap state. | `brew update`, then install or upgrade again. |
| `SHA256 mismatch` | The formula on `main` and the release asset disagree, usually after an asset was re-uploaded. | Wait for the next nightly, or tell us in an [issue](https://github.com/outlmd/outl/issues). The maintainer fix is below. |
| macOS says `"outl.app" Not Opened` | The desktop dmg is unsigned for now. | [First-launch Gatekeeper warning](#first-launch-gatekeeper-warning). |
| You tapped `avelino/outl` before | The repo moved to the `outlmd` org and a tap name is not a redirect. | `brew untap avelino/outl`, then the tap commands at the top. Installed formulae keep working. |

### Maintainers

**A release published but the formula never moved** — check whether `update_tap` ran at all, not whether it failed.
A job's implicit `success()` reads the whole ancestor tree rather than its direct `needs`, so any failed job upstream of `publish_release` skipped this one, even with `publish_release` green.
`build_android` is best-effort and did exactly that three times; v0.12.0-beta.207 published while the formula stayed on `.206`, and no job went red to say so.
`update_tap` carries `!cancelled()` now, so what keeps it out is its own condition, a release that never published, and no longer a failure somewhere else in the run.
Any new job added upstream needs the same guard, or it inherits the same silence.

**Tap update commits but `brew install` still pulls the old version** — run `brew update` first; Homebrew caches tap state.

**`brew install outl` (or `outl-beta`) fails with `SHA256 mismatch`**, the formula on `main` drifted from the release asset.
Usually means someone re-uploaded an asset on the GitHub release.
Re-trigger the failed release via `workflow_dispatch` and `update_tap` will re-render with the current SHAs.

**A manual edit on `Formula/*.rb` got bumped over** — partly by design.
The job rewrites the `version`, the bottle `root_url` and every `# anchor:`ed digest in place; it does **not** template the file, so structure (platform blocks, `test do`, `conflicts_with`) is edited here and survives.
Adding a platform therefore takes four edits in one PR: the entry in [`scripts/release_assets.py`](../scripts/release_assets.py), the matrix leg in `release.yml`, its two entries in that workflow's `update_tap` loops, and the `url` / `sha256` / bottle anchors here.
`scripts/check-release-assets.py --manifest` (run by `hygiene.yml`) fails when those disagree, which is the one failure mode none of the files can see on its own.

**Renaming the binary or adding a second binary** — `bin.install "outl"` ships the `outl` executable only.
If/when outl grows additional binaries (e.g.
`outl-tui` as a separate binary), add them to that line and to the `Stage artifact` step in `release.yml`, which is what puts files in the tarball.
