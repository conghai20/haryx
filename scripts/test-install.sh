#!/bin/sh
# Offline tests for scripts/install.sh: a fake signed app in a local "release" served over file://.
#   scripts/test-install.sh
set -eu

REPO=$(cd "$(dirname "$0")/.." && pwd)
INSTALL="$REPO/scripts/install.sh"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
VERSION=9.9.9
FAILURES=0

fail() { echo "FAIL: $1" >&2; FAILURES=$((FAILURES + 1)); }
pass() { echo "ok: $1"; }

# A minimal app bundle with an executable and an ad-hoc signature, like the real ad-hoc DMG build.
make_app() { # dir marker
  mkdir -p "$1/HaryX.app/Contents/MacOS"
  cat > "$1/HaryX.app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.haryx.install-test</string>
<key>CFBundleExecutable</key><string>HaryX</string>
<key>CFBundleShortVersionString</key><string>$2</string>
</dict></plist>
EOF
  cp /usr/bin/true "$1/HaryX.app/Contents/MacOS/HaryX"
  mkdir -p "$1/HaryX.app/Contents/Resources/bin"
  cp /usr/bin/true "$1/HaryX.app/Contents/Resources/bin/haryx"
  codesign --force --sign - "$1/HaryX.app" 2>/dev/null
}

# Lay out a release like GitHub's: <base>/download/v<version>/HaryX-<version>.dmg(.sha256).
make_release() { # base
  stage="$WORK/stage"
  rm -rf "$stage" && mkdir -p "$stage"
  make_app "$stage" "$VERSION"
  dir="$1/download/v$VERSION"
  mkdir -p "$dir"
  hdiutil create -quiet -volname HaryX -srcfolder "$stage" -fs HFS+ -format UDZO "$dir/HaryX-$VERSION.dmg"
  # The real checksum file names the DMG by its absolute build path; the installer must cope.
  (cd "$dir" && shasum -a 256 "$PWD/HaryX-$VERSION.dmg" > "HaryX-$VERSION.dmg.sha256")
}

# Every run gets a scratch HOME and a PATH without ~/.local/bin, so linking the CLI never touches
# the real ~/.local/bin or shell profile.
TEST_HOME="$WORK/home"
TEST_PATH=/usr/bin:/bin:/usr/sbin:/sbin
run_install() { # base install_dir
  HOME="$TEST_HOME" SHELL=/bin/zsh PATH="$TEST_PATH" \
    HARYX_BASE_URL="file://$1" HARYX_VERSION="$VERSION" HARYX_INSTALL_DIR="$2" HARYX_NO_OPEN=1 \
    sh "$INSTALL" > "$WORK/out.log" 2>&1
}

version_of() { defaults read "$1/HaryX.app/Contents/Info.plist" CFBundleShortVersionString 2>/dev/null; }

# 1. Fresh install: app present, signature valid, no quarantine flag.
BASE="$WORK/release"
make_release "$BASE"
DEST="$WORK/apps1"
mkdir -p "$DEST"
if run_install "$BASE" "$DEST"; then
  [ "$(version_of "$DEST")" = "$VERSION" ] && pass "fresh install copies the app" || fail "fresh install: wrong or missing app"
  codesign --verify --strict "$DEST/HaryX.app" 2>/dev/null && pass "signature intact" || fail "signature broken"
  xattr -p com.apple.quarantine "$DEST/HaryX.app" >/dev/null 2>&1 && fail "quarantine flag set" || pass "no quarantine flag"
else
  fail "fresh install exited non-zero: $(cat "$WORK/out.log")"
fi

# 2. Upgrade: an older app is replaced.
DEST="$WORK/apps2"
mkdir -p "$DEST"
make_app "$DEST" 0.0.1
if run_install "$BASE" "$DEST"; then
  [ "$(version_of "$DEST")" = "$VERSION" ] && pass "upgrade replaces the old app" || fail "upgrade kept the old app"
else
  fail "upgrade exited non-zero: $(cat "$WORK/out.log")"
fi

# 3. Checksum mismatch: refuse, and leave the existing app untouched.
BAD="$WORK/bad"
make_release "$BAD"
echo "0000000000000000000000000000000000000000000000000000000000000000  x.dmg" \
  > "$BAD/download/v$VERSION/HaryX-$VERSION.dmg.sha256"
DEST="$WORK/apps3"
mkdir -p "$DEST"
make_app "$DEST" 0.0.1
if run_install "$BAD" "$DEST"; then
  fail "bad checksum was accepted"
else
  grep -q "checksum" "$WORK/out.log" && pass "bad checksum refused" || fail "bad checksum: unclear error: $(cat "$WORK/out.log")"
  [ "$(version_of "$DEST")" = "0.0.1" ] && pass "existing app kept on failure" || fail "existing app changed on failure"
fi

# 4. Missing release: clear error, nothing installed.
DEST="$WORK/apps4"
mkdir -p "$DEST"
if run_install "$WORK/nowhere" "$DEST"; then
  fail "missing release was accepted"
else
  [ ! -e "$DEST/HaryX.app" ] && pass "missing release installs nothing" || fail "missing release left an app"
fi

# 5. The latest version comes from the HaryX API when HARYX_VERSION is not set. The notes name
#    another tag on purpose: only the release's own tag_name counts.
API="$WORK/api"
mkdir -p "$API/releases"
printf '{"tag_name":"v%s","published_at":"2026-12-01T00:00:00Z","body":"Not \\"tag_name\\":\\"v0.0.2\\", a, b","assets":[]}\n' \
  "$VERSION" > "$API/releases/latest"
DEST="$WORK/apps5"
mkdir -p "$DEST"
if HOME="$TEST_HOME" PATH="$TEST_PATH" HARYX_BASE_URL="file://$BASE" HARYX_API_URL="file://$API" HARYX_INSTALL_DIR="$DEST" HARYX_NO_OPEN=1 \
    sh "$INSTALL" > "$WORK/out.log" 2>&1; then
  [ "$(version_of "$DEST")" = "$VERSION" ] && pass "latest version read from the API" || fail "API version: wrong app"
else
  fail "API version lookup failed: $(cat "$WORK/out.log")"
fi
if HOME="$TEST_HOME" PATH="$TEST_PATH" HARYX_BASE_URL="file://$BASE" HARYX_API_URL="file://$WORK/nowhere" HARYX_INSTALL_DIR="$DEST" HARYX_NO_OPEN=1 \
    sh "$INSTALL" > "$WORK/out.log" 2>&1; then
  fail "unreachable API was accepted"
else
  grep -q "cannot reach" "$WORK/out.log" && pass "unreachable API refused" || fail "unreachable API: unclear error: $(cat "$WORK/out.log")"
fi

# 6. The bundled CLI is linked in ~/.local/bin, which is put on PATH in the login profile once.
rm -rf "$TEST_HOME"
DEST="$WORK/apps6"
mkdir -p "$DEST"
if run_install "$BASE" "$DEST" && run_install "$BASE" "$DEST"; then
  [ "$(readlink "$TEST_HOME/.local/bin/haryx")" = "$DEST/HaryX.app/Contents/Resources/bin/haryx" ] \
    && pass "haryx linked into the installed app" || fail "haryx not linked: $(cat "$WORK/out.log")"
  [ "$(grep -c '.local/bin' "$TEST_HOME/.zprofile" 2>/dev/null)" = "1" ] \
    && pass "~/.local/bin added to PATH once" || fail "profile PATH line missing or repeated"
else
  fail "CLI link run exited non-zero: $(cat "$WORK/out.log")"
fi
# Another haryx already on PATH is left alone, and so is the profile.
rm -rf "$TEST_HOME" && mkdir -p "$WORK/other" && cp /usr/bin/true "$WORK/other/haryx"
if HOME="$TEST_HOME" SHELL=/bin/zsh PATH="$WORK/other:$TEST_PATH" HARYX_BASE_URL="file://$BASE" \
    HARYX_VERSION="$VERSION" HARYX_INSTALL_DIR="$DEST" HARYX_NO_OPEN=1 sh "$INSTALL" > "$WORK/out.log" 2>&1; then
  [ ! -e "$TEST_HOME/.local/bin/haryx" ] && [ ! -e "$TEST_HOME/.zprofile" ] \
    && pass "existing haryx on PATH left alone" || fail "linked over an existing haryx"
else
  fail "install with an existing haryx exited non-zero: $(cat "$WORK/out.log")"
fi
rm -rf "$TEST_HOME"
if HARYX_NO_PATH=1 run_install "$BASE" "$DEST"; then
  [ ! -e "$TEST_HOME/.local/bin/haryx" ] && pass "HARYX_NO_PATH=1 skips the link" || fail "HARYX_NO_PATH=1 still linked"
else
  fail "HARYX_NO_PATH run exited non-zero: $(cat "$WORK/out.log")"
fi

# 7. No disk image left mounted by any run.
hdiutil info | grep -q "$WORK" && fail "a disk image is still mounted" || pass "no disk image left mounted"

[ "$FAILURES" -eq 0 ] && echo "all install tests passed" || { echo "$FAILURES failure(s)" >&2; exit 1; }
