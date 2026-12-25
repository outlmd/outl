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
  version "0.15.0"
  license "MIT"

  bottle do
    root_url "https://github.com/outlmd/outl/releases/download/v0.15.0" # anchor: bottle-root-url
    sha256 cellar: :any_skip_relocation, arm64_ventura: "af7c8818e675f0c4bdcb1c0e4910263ef800270944541f79ef7ad448dee118a2" # anchor: bottle-macos-arm64
    sha256 cellar: :any_skip_relocation, ventura: "81bfc68c11398ab50f9d47fd2ec235aec4b39f3cf948d0dd9eb77ecb9b42655f" # anchor: bottle-macos-x64
    sha256 cellar: :any_skip_relocation, x86_64_linux: "065549df33b55adc4fc6fb762db6e8e37a23973f208fa457c660991adf2cc1bf" # anchor: bottle-linux-x64
    sha256 cellar: :any_skip_relocation, arm64_linux: "a301c27b3aa6bb8ccb52f6a0cd7f19ad53ca1362ff0ba50028d78572bedd52df" # anchor: bottle-linux-arm64
  end

  on_macos do
    on_arm do
      url "https://github.com/outlmd/outl/releases/download/v#{version}/outl-macos-arm64.tar.gz"
      sha256 "79375b7bb67d75e9188cd203dace2b2b7c0b3eca0aa89649e570a75522453bec" # anchor: macos-arm64
    end
    on_intel do
      url "https://github.com/outlmd/outl/releases/download/v#{version}/outl-macos-x64.tar.gz"
      sha256 "133475705cee475f675dcf28d0135703476fb84699f89eb8c482b23308d5441d" # anchor: macos-x64
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/outlmd/outl/releases/download/v#{version}/outl-linux-x64.tar.gz"
      sha256 "9bad040b8c2000c822a8cc8c5b50324004b60aaef3054f282de96603acd27a75" # anchor: linux-x64
    end
    # ARM64 Linux is a Tier 1 Homebrew platform since 5.0.0, and the
    # binary is built natively (`blacksmith-8vcpu-ubuntu-2204-arm`), not
    # emulated.
    on_arm do
      url "https://github.com/outlmd/outl/releases/download/v#{version}/outl-linux-arm64.tar.gz"
      sha256 "8b0a2e0d3a2db2cb9576a6b3250d80fc4d2cc43599b4a55e29cefb2772dacfd7" # anchor: linux-arm64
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
