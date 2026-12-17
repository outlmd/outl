# This file is maintained by `.github/workflows/release.yml`.
# Every GA release (a `vX.Y.Z` tag) runs `update_tap`, which bumps the
# `version` line and the download `sha256` lines below in place. The
# `# anchor:` comments are how the workflow finds the right lines: do
# not remove them. One download anchor per platform the `build` matrix
# ships. Beta builds are served by `Formula/outl-beta.rb`.
#
# There is deliberately no `bottle do` block yet. Homebrew derives the
# bottle name from the formula name (`outl-<version>.<tag>.bottle.tar.gz`,
# with `outl/<version>/bin/outl` inside), the v0.14.0 release is immutable
# and carries only the `outl-beta-*` bottles, and those cannot be poured
# by a formula named `outl`. Without a bottle, Homebrew treats the install
# as a build from source and runs its developer tools checks on macOS
# (see docs/homebrew.md). The first GA after v0.14.0 ships stable bottles,
# and `update_tap` inserts the block then, once the bottle digests exist.
class Outl < Formula
  desc "Local-first outliner with CRDT sync"
  homepage "https://outl.app"
  version "0.14.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/outlmd/outl/releases/download/v#{version}/outl-macos-arm64.tar.gz"
      sha256 "0debe40310866a80805855459cc143b882fa1c52a9d273fd1f6af57777962e98" # anchor: macos-arm64
    end
    on_intel do
      url "https://github.com/outlmd/outl/releases/download/v#{version}/outl-macos-x64.tar.gz"
      sha256 "be04f7fcba85645291f4e5f19aae25c0b17f72889b11f18c3552baa9c6a775c8" # anchor: macos-x64
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/outlmd/outl/releases/download/v#{version}/outl-linux-x64.tar.gz"
      sha256 "e92eaaf39056d181d672639b5fc240a7abf9fdb107c929b159b6283741d5f508" # anchor: linux-x64
    end
    # ARM64 Linux is a Tier 1 Homebrew platform since 5.0.0, and the
    # binary is built natively (`blacksmith-8vcpu-ubuntu-2204-arm`), not
    # emulated.
    on_arm do
      url "https://github.com/outlmd/outl/releases/download/v#{version}/outl-linux-arm64.tar.gz"
      sha256 "10f0de57b7001367f189b774e234648399ce79743b203abff76364e5fd45626d" # anchor: linux-arm64
    end
  end

  # Stable and beta share the same `outl` binary name. Refuse to install
  # both side-by-side: `brew unlink outl-beta` (or `outl`) before
  # switching channels.
  conflicts_with "outl-beta", because: "both install the `outl` binary"

  def install
    bin.install "outl"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/outl --version")
  end
end
