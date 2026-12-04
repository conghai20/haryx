#!/bin/sh
# Install or update the HaryX macOS app (with the bundled haryx CLI) from GitHub releases:
#
#   curl -fsSL https://raw.githubusercontent.com/conghai20/haryx/main/scripts/install.sh | sh
#
# curl does not mark what it downloads as "from the internet", so macOS opens the app without the
# Privacy & Security approval a browser-downloaded DMG needs. The DMG is checked against the release's
# SHA-256 file before anything is installed.
#
# Environment (all optional):
#   HARYX_VERSION      install this version (e.g. 0.1.1) instead of the latest release
#   HARYX_INSTALL_DIR  where HaryX.app goes (default /Applications)
#   HARYX_NO_OPEN=1    do not launch the app after installing
#   HARYX_NO_PATH=1    do not put the haryx command on PATH
#   HARYX_BASE_URL     releases base URL (default https://github.com/conghai20/haryx/releases)
#   HARYX_API_URL      HaryX API asked for the latest release (default https://haryx.wecoap.com/api/v1)
set -eu

APP_NAME="HaryX.app"
DEFAULT_BASE_URL="https://github.com/conghai20/haryx/releases"
DEFAULT_API_URL="https://haryx.wecoap.com/api/v1"
MIN_MACOS_MAJOR=26
QUIT_WAIT_SECONDS=10

say() { printf '%s\n' "$*"; }
die() { printf 'haryx install: %s\n' "$*" >&2; exit 1; }

check_platform() {
  [ "$(uname -s)" = "Darwin" ] || die "HaryX is a macOS app. For the CLI on other systems, see the README."
  [ "$(uname -m)" = "arm64" ] || die "the HaryX app is built for Apple silicon (arm64) only."
  major=$(sw_vers -productVersion | cut -d. -f1)
  [ "$major" -ge "$MIN_MACOS_MAJOR" ] || die "HaryX needs macOS $MIN_MACOS_MAJOR or later (this Mac: $(sw_vers -productVersion))."
}

# The latest version, from the HaryX API's latest release. Its first field is tag_name, so the
# first match is the release's own, whatever the notes after it say.
resolve_version() { # api_url
  if [ -n "${HARYX_VERSION:-}" ]; then
    printf '%s' "${HARYX_VERSION#v}"
    return
  fi
  json=$(curl -fsSL "$1/releases/latest") || die "cannot reach $1/releases/latest"
  tag=$(printf '%s' "$json" | tr ',' '\n' \
    | sed -n 's/^[{[:space:]]*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)
  [ -n "$tag" ] || die "no published release found at $1/releases/latest"
  printf '%s' "${tag#v}"
}

download() { # url dest
  curl -fsSL --retry 2 -o "$2" "$1" || die "download failed: $1"
}

# The checksum file's first field is the hash; its file name may be an absolute build path, so it is ignored.
verify_checksum() { # dmg sha_file
  expected=$(awk 'NR==1 {print $1}' "$2")
  actual=$(shasum -a 256 "$1" | awk '{print $1}')
  [ -n "$expected" ] && [ "$expected" = "$actual" ] \
    || die "checksum mismatch for $(basename "$1"); nothing was installed."
}

# Quit a running copy of the app at this exact path the normal way. Never force-kills.
quit_running_app() { # app_path
  pgrep -f "$1/Contents/MacOS/" >/dev/null 2>&1 || return 0
  bundle_id=$(defaults read "$1/Contents/Info.plist" CFBundleIdentifier 2>/dev/null) \
    || die "HaryX is running and its bundle id is unreadable; quit it and run this again."
  say "Quitting the running HaryX..."
  osascript -e "tell application id \"$bundle_id\" to quit" >/dev/null 2>&1 || true
  waited=0
  while pgrep -f "$1/Contents/MacOS/" >/dev/null 2>&1; do
    [ "$waited" -lt "$QUIT_WAIT_SECONDS" ] || die "HaryX did not quit; quit it and run this again."
    sleep 1
    waited=$((waited + 1))
  done
}

# Copy the new app next to the old one, then swap; the old app comes back if the swap fails.
install_app() { # source_app install_dir
  target="$2/$APP_NAME"
  staged="$2/.$APP_NAME.new.$$"
  backup="$2/.$APP_NAME.old.$$"
  ditto "$1" "$staged" || { rm -rf "$staged"; die "cannot write to $2 (try HARYX_INSTALL_DIR=~/Applications)."; }
  if [ -e "$target" ]; then
    mv "$target" "$backup" || { rm -rf "$staged"; die "cannot replace $target"; }
  fi
  if ! mv "$staged" "$target"; then
    [ -e "$backup" ] && mv "$backup" "$target"
    rm -rf "$staged"
    die "cannot move the new app into $2"
  fi
  rm -rf "$backup"
  codesign --verify --strict "$target" 2>/dev/null || die "the installed app's signature does not verify: $target"
}

is_haryx_link() { # path
  [ -L "$1" ] && readlink "$1" | grep -q 'HaryX\.app/'
}

# The login shell's profile, where a PATH line is read by every new terminal window.
shell_profile() {
  case "${SHELL:-}" in
    */zsh) printf '%s' "$HOME/.zprofile" ;;
    */bash) printf '%s' "$HOME/.bash_profile" ;;
    *) printf '%s' "$HOME/.profile" ;;
  esac
}

# Put the bundled CLI on PATH as the app's "Install for Me Only" does: a link in ~/.local/bin (no
# password), which updates with the app. A haryx already on PATH (Homebrew, cargo, the app's
# /usr/local/bin link) and a file that is not a HaryX link are left alone.
link_cli() { # app_path
  [ "${HARYX_NO_PATH:-}" = "1" ] && return 0
  bundled="$1/Contents/Resources/bin/haryx"
  [ -x "$bundled" ] || return 0
  bin="$HOME/.local/bin"
  link="$bin/haryx"
  existing=$(command -v haryx 2>/dev/null || true)
  if [ -n "$existing" ] && [ "$existing" != "$link" ]; then
    # A HaryX link elsewhere (the app's /usr/local/bin one) already follows this app.
    if is_haryx_link "$existing"; then say "haryx is on PATH at $existing"; else say "haryx is already on PATH at $existing; left as is."; fi
    return 0
  fi
  if { [ -e "$link" ] || [ -L "$link" ]; } && ! is_haryx_link "$link"; then
    say "$link is not a HaryX link; left as is."
    return 0
  fi
  mkdir -p "$bin" && ln -sfh "$bundled" "$link" || { say "Could not link haryx in $bin"; return 0; }
  case ":$PATH:" in
    *":$bin:"*) say "haryx is on PATH at $link" ;;
    *)
      profile=$(shell_profile)
      line='export PATH="$HOME/.local/bin:$PATH"'
      if grep -qsF "$line" "$profile" || printf '\n# Added by the HaryX installer\n%s\n' "$line" 2>/dev/null >> "$profile"; then
        say "Linked haryx at $link and added ~/.local/bin to PATH in $profile; open a new terminal to use it."
      else
        say "Linked haryx at $link. Add ~/.local/bin to your PATH to use it."
      fi
      ;;
  esac
}

main() {
  check_platform
  base=${HARYX_BASE_URL:-$DEFAULT_BASE_URL}
  install_dir=${HARYX_INSTALL_DIR:-/Applications}
  [ -d "$install_dir" ] || die "install folder does not exist: $install_dir"

  version=$(resolve_version "${HARYX_API_URL:-$DEFAULT_API_URL}")
  dmg_name="HaryX-$version.dmg"
  work=$(mktemp -d)
  mount="$work/mnt"
  trap 'hdiutil detach -quiet "$mount" >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
  trap 'exit 130' INT TERM

  say "Downloading HaryX $version..."
  download "$base/download/v$version/$dmg_name" "$work/$dmg_name"
  download "$base/download/v$version/$dmg_name.sha256" "$work/$dmg_name.sha256"
  verify_checksum "$work/$dmg_name" "$work/$dmg_name.sha256"

  mkdir -p "$mount"
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount" "$work/$dmg_name" \
    || die "cannot open the disk image $dmg_name"
  [ -d "$mount/$APP_NAME" ] || die "$dmg_name does not contain $APP_NAME"

  quit_running_app "$install_dir/$APP_NAME"
  install_app "$mount/$APP_NAME" "$install_dir"
  hdiutil detach -quiet "$mount" >/dev/null 2>&1 || true
  say "Installed HaryX $version in $install_dir/$APP_NAME"
  link_cli "$install_dir/$APP_NAME"

  if [ "${HARYX_NO_OPEN:-}" != "1" ]; then
    open "$install_dir/$APP_NAME"
  fi
}

# Everything runs from here, so a partly downloaded script does nothing.
main "$@"
