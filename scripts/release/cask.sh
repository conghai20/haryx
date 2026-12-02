#!/bin/bash
# Render the Homebrew cask for the HaryX macOS app from the release checksum:
#   scripts/release/cask.sh [dist-dir] > haryx-cask.rb
# Needs HaryX-<version>.dmg.sha256 in dist-dir (default dist/). Publish the result to the tap repo
# (conghai20/homebrew-tap, Casks/haryx.rb); publish.yml does this when PUBLISH_HOMEBREW is set.
set -euo pipefail

REPO=$(cd "$(dirname "$0")/../.." && pwd)
DIST=${1:-$REPO/dist}
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$REPO/cli/Cargo.toml" | head -1)
FILE="$DIST/HaryX-$VERSION.dmg.sha256"
[[ -f "$FILE" ]] || { echo "error: missing $FILE" >&2; exit 1; }
SHA=$(cut -d' ' -f1 < "$FILE")

cat <<RUBY
cask "haryx" do
  version "$VERSION"
  sha256 "$SHA"

  url "https://github.com/conghai20/haryx/releases/download/v#{version}/HaryX-#{version}.dmg"
  name "HaryX"
  desc "Unified control center for AI coding accounts, usage and sessions"
  homepage "https://github.com/conghai20/haryx"

  # The app updates itself (HaryX › About & Updates), so brew leaves upgrades to it.
  auto_updates true
  depends_on macos: :tahoe

  app "HaryX.app"
  # The app carries its own haryx CLI; this puts it on PATH. Install either this cask or the
  # haryx formula, not both: they would link the same command.
  binary "#{appdir}/HaryX.app/Contents/Resources/bin/haryx"

  zap trash: "~/Library/Preferences/dev.haryx.app.plist"

  caveats <<~EOS
    HaryX is not notarized yet, so macOS blocks its first launch. Allow it once with:
      xattr -dr com.apple.quarantine "#{appdir}/HaryX.app"
  EOS
end
RUBY
