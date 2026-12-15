#!/bin/zsh
# Build a distributable HaryX.dmg with the haryx CLI bundled in the app.
#   scripts/package-dmg.sh             → apps/macos/build/HaryX-<version>.dmg (ad-hoc signed)
# HaryX has no Developer ID certificate, so the app is ad-hoc signed and not notarized.
set -euo pipefail

ROOT=${0:A:h:h}            # apps/macos
REPO=${ROOT:h:h}           # repository root
BUILD="$ROOT/build"
APP="$BUILD/HaryX.app"
VERSION=$(sed -n 's/^VERSION="\(.*\)"/\1/p' "$ROOT/scripts/build.sh")
DMG="$BUILD/HaryX-$VERSION.dmg"

# 1. The CLI, built for this Mac's architecture like the app.
(cd "$REPO/cli" && cargo build --release -p haryx)
# cargo puts it under CARGO_TARGET_DIR when that is set (one build folder shared by checkouts).
CLI="${CARGO_TARGET_DIR:-$REPO/cli/target}/release/haryx"

# 2. The app, then the CLI inside it (Contents/Resources/bin/haryx, the app's last-resort lookup).
"$ROOT/scripts/build.sh"
mkdir -p "$APP/Contents/Resources/bin"
cp "$CLI" "$APP/Contents/Resources/bin/haryx"

# 3. Ad-hoc sign inside-out: the nested executable first, then the bundle.
SIGN=(codesign --force --sign - --timestamp=none)
"${SIGN[@]}" "$APP/Contents/Resources/bin/haryx"
"${SIGN[@]}" "$APP"
codesign --verify --strict --deep "$APP"

# 4. The disk image: the app plus an Applications link to drag onto.
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
hdiutil create -quiet -volname "HaryX" -srcfolder "$STAGE" -fs HFS+ -format UDZO "$DMG"

# Name the file without its folder, so `shasum -c` works wherever the DMG is downloaded.
(cd "$(dirname "$DMG")" && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
echo "Built $DMG"
