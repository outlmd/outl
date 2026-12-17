# Scoop bucket (Windows)

outl ships a [Scoop](https://scoop.sh) manifest from the same `outlmd/outl` repo as the Homebrew tap, so there is no separate bucket repository to add.

```powershell
scoop bucket add outl https://github.com/outlmd/outl
scoop install outl/outl
outl --version
outl init $HOME\notes
```

That puts `outl.exe` on your PATH, unprivileged, under `~\scoop\apps\outl\`.
`outl --help` lists the commands, `outl init <dir>` creates a workspace, and `outl` with no arguments opens the TUI.
Next: the [command line quick start](cli-quickstart.md).

| You want | Command |
|---|---|
| Update | `scoop update outl` |
| Stay on this version | `scoop hold outl` (undo with `scoop unhold outl`) |
| Uninstall | `scoop uninstall outl` |
| Check what is installed | `scoop list outl` |

Uninstalling removes the program only.
Your workspace folder and the device settings stay on disk.
Scoop installs the CLI, the TUI and the MCP server, which are one `outl.exe`.
The desktop app is a separate installer: [below](#the-desktop-app-is-not-a-scoop-package).

| Path | What it ships |
|---|---|
| [`/bucket/outl.json`](../bucket/outl.json) | Stable CLI / TUI / MCP server, pinned to the latest GA release (`vX.Y.Z` tag) and bumped by `update_tap`. |
| [`/bucket/outl-beta.json`](../bucket/outl-beta.json) | Beta CLI / TUI / MCP server, cut nightly (06:00 UTC) on the nights `main` moved. Install it with `scoop install outl/outl-beta`. |

Both architectures are served from one manifest: `64bit` is the x64 build, `arm64` is a native ARM64 binary rather than an x64 one under emulation.
Scoop picks the one matching the machine, so the install line is the same either way.

## Updating

```powershell
scoop update          # refresh the bucket
scoop update outl
```

`scoop status` shows when a newer release has landed.
Each manifest carries a `checkver` block pointing at the repo's releases feed, which is also what Scoop's own update tooling reads.
The stable regex matches `vX.Y.Z` tags only, and the beta one matches `-beta.N` tags only, so neither channel offers the other's builds.

The stable channel moves on each GA release.
The beta channel is cut **nightly, on the nights `main` moved**, so `scoop update` is worth running about once a day if you are on it.
`scoop hold outl` pins the installed version until you `scoop unhold` it.

## Stable and beta

Same channel split as [the Homebrew tap](homebrew.md): `outl` is the stable manifest, bumped on GA tags, and `outl-beta` is cut nightly when `main` moved.
They install the same `outl.exe`, so run one or the other, not both.
To switch, `scoop uninstall outl` and then `scoop install outl/outl-beta` (or the other way round).

## The desktop app is not a Scoop package

The GUI ships as an NSIS installer (`outl-desktop-windows-x86_64-setup.exe`, `outl-desktop-windows-aarch64-setup.exe`) on each [GitHub release](https://github.com/outlmd/outl/releases), and Scoop's model is a portable app directory rather than an installer that writes to Program Files and the registry.
Wrapping the installer in a manifest is possible and is not done here: the install would not be portable, which is the property people add a bucket for.
See [Getting started → Desktop app on Windows](getting-started.md#windows).

## winget and Chocolatey

Neither is published today.
Both are central repositories rather than user-added buckets, so each needs a pull request into somebody else's repo per release, with a review queue in between — the opposite of the "one commit on `main` and every channel moves" shape the release workflow has.
`winget` is the one worth doing next, because it ships with Windows; it is tracked with the rest of the packaging work in [issue #413](https://github.com/outlmd/outl/issues/413).

## How updates happen

`release.yml`'s `update_tap` job bumps this manifest in the same pass as the Homebrew formula and the desktop cask, after a release publishes.
It rewrites `version`, both `architecture.*.url` values and both `architecture.*.hash` values with `jq` — the manifest is JSON, so there is a parser for it and no anchor comments are needed.

**The urls carry a concrete version, not `$version`.**
Scoop expands that token only inside `autoupdate`, which is the block a bucket maintainer runs against a new release; a client reads `architecture.*.url` exactly as written.
This file said the opposite from the day the manifest landed, and so did the manifest's own comment, so every `scoop install` asked GitHub for `/download/v$version/outl-windows-x64.zip` and got a 404.
The package was uninstallable through 18 version bumps, reported twice before anyone could act on it ([#413](https://github.com/outlmd/outl/issues/413), [#498](https://github.com/outlmd/outl/issues/498)).
Each concrete url is derived from its `autoupdate` template during the bump rather than written a second time, so the url shape has one owner.

Three rules that the job enforces rather than hopes for:

- **A manifest moves only when every asset it points at is on the release.**
  Both Windows zips, in this case.
  A manifest carrying a new `version` and a previous release's digest is a hash mismatch at install time, which is strictly worse than one still pointing at a release that exists — so a release missing one of them leaves this file alone and says so in the run summary.
  The next release picks it up.
- **The architectures here and the build matrix cannot drift.**
  `scripts/check-release-assets.py --manifest` (run by `hygiene.yml`) fails when an `architecture` block has no build leg behind it, or a Windows build leg has no block here.
  It also fails when `autoupdate.architecture` and `architecture` serve different sets, because the bump derives one from the other.
- **A url cannot go back to being a template.**
  The same check fails on a literal `$version` in `architecture.*.url`, and on a url whose version disagrees with the manifest's own — that one installs one release and checks it against another's digest.
  The asset-name check that was already here answers "yes" to a templated url, which is how #498 passed it on every run.

## Troubleshooting

**`outl` is not recognized right after install**: open a new terminal.
Scoop adds its shims to your `PATH` for new sessions, and the one you installed from does not see them yet.

**`scoop install` fails with a hash mismatch** — the manifest on `main` drifted from the release asset, usually because an asset was re-uploaded.
Re-run the release via `workflow_dispatch`; the bump re-renders from the current digests.

**`scoop install outl/outl` (or `outl/outl-beta`) says the bucket is unknown**, `scoop bucket add outl https://github.com/outlmd/outl` is the custom-URL form; without the URL, Scoop looks for a bucket named `outl` in its directory, where this one is not listed.

**ARM64 machine installed the x64 build**, check `scoop cat outl` against `$env:PROCESSOR_ARCHITECTURE`.
Scoop resolves `arm64` on Windows 11 ARM; on Windows 10 ARM it falls back to `64bit`, which runs under emulation.
