# Releasing HaryX

One tag builds every artifact; publishing the resulting draft release pushes to the registries.

## Channels

| Channel | What ships | Built by | Source |
| --- | --- | --- | --- |
| GitHub Releases | `haryx-v<ver>-<target>.tar.gz` (+ `.sha256`) for `aarch64`/`x86_64` macOS and Linux (musl, static) | `release.yml` → `binaries` | `scripts/release/package.sh` |
| Homebrew | `haryx.rb` formula installing the release tarballs | `release.yml` → `release`, `publish.yml` → `homebrew` | `scripts/release/formula.sh` |
| crates.io | `haryx-core`, then `haryx` (`cargo install --locked haryx`) | `publish.yml` → `crates` | `cli/` |
| PyPI | binary-only wheels per platform (`pipx`/`uv tool install haryx`) | `release.yml` → `wheels`, `publish.yml` → `pypi` | `packaging/pypi` (maturin) |
| npm | `@conghai20/haryx` (npm refuses `haryx` as too close to `vary`): a shim that downloads the release binary for the platform and verifies its SHA-256 | `publish.yml` → `npm` | `packaging/npm` |
| DMG | `HaryX-<app ver>.dmg`: the menu bar app with `haryx` bundled in `Contents/Resources/bin`; the app offers to link it onto the PATH | `release.yml` → `dmg` | `apps/macos/scripts/package-dmg.sh` |
| Homebrew cask | the DMG's app; `binary "#{appdir}/HaryX.app/Contents/Resources/bin/haryx"` links the CLI; `auto_updates`, since the app updates itself | `release.yml` → `release` | `scripts/release/cask.sh` |

npm 12 no longer runs install scripts by default, so the npm shim downloads the binary on its first
run when `postinstall` was skipped. The app finds the bundled CLI last, so a Homebrew/cargo/pip
install always wins and stays upgradable with `haryx upgrade`.

The DMG installs the CLI too: on first launch the app offers to link the bundled `haryx` into
`~/.local/bin` and put that folder first on PATH in the shell's startup file (no prompt);
Preferences › Terminal command does the same later. It is a symlink into the app, so updating the
app updates the command, and it never replaces a `haryx` installed another way (it only goes in
front of it). The cask's `binary` stanza links the same file.

## Steps

0. Review what the release carries (`CHANGELOG.md` `[Unreleased]`, the PRs merged since the last
   tag) and bring the landing site up to date in a PR before tagging: "What it does"
   (`components/Features.astro`), the roadmap (`components/Roadmap.astro`, with `docs/roadmap.md`),
   the platform cards (`pages/index.astro`), the docs pages, and the user guide
   (`docs/user-guide.md` and `pages/docs/guide.astro`, kept in step).
   Flip the release flags in `apps/landing/src/lib/providers.ts` for what ships. This step is
   required (`CLAUDE.md`, "every release ships its features on the landing site").
1. Move the `## [Unreleased]` entries of `CHANGELOG.md` under `## [<version>] - <date>` (Breaking
   changes first) and add its compare link. The release notes are that section
   (`scripts/release/notes.sh <version>`); the release fails without it.
2. Bump the version in `cli/Cargo.toml` (`[workspace.package]`) and `packaging/npm/package.json`
   (CI refuses a mismatch); bump `VERSION` in `apps/macos/scripts/build.sh` for an app release.
3. `git tag v<version> && git push origin v<version>`.
4. Wait for `Release`; review the draft release and its assets.
5. Publish the draft. `Publish` then runs the registries that are switched on.
6. `Publish` pushes `haryx.rb` and `haryx-cask.rb` to the tap repo (`conghai20/homebrew-tap`,
   `Formula/haryx.rb` and `Casks/haryx.rb`). Without `PUBLISH_HOMEBREW`, copy them there by hand.

## One-time setup

- **Repository variables** (Settings → Variables → Actions): `PUBLISH_CRATES`, `PUBLISH_PYPI`,
  `PUBLISH_NPM`, `PUBLISH_HOMEBREW` = `true` to enable each channel. Unset means skipped.
- **crates.io:** `CARGO_REGISTRY_TOKEN` secret (a token scoped to publish `haryx`, `haryx-core`).
- **PyPI:** trusted publishing — add this repo, workflow `publish.yml`, environment `pypi` as a
  publisher of project `haryx` on pypi.org. No token is stored.
- **npm:** trusted publishing — no token is stored. npm only lets an existing package trust a
  workflow, so publish the first version by hand (`cd packaging/npm && npm login && npm publish
  --access public`), then `npm trust github @conghai20/haryx --file publish.yml --repo conghai20/haryx --allow-publish`
  (or the package's Settings → Trusted Publisher on npmjs.com).
- **No code signing:** HaryX has no Apple Developer ID or Windows code-signing certificate. The DMG
  is ad-hoc signed and not notarized, so Gatekeeper blocks its first open; the Windows installer is
  unsigned, so SmartScreen warns on a browser download.
- **Homebrew tap:** `conghai20/homebrew-tap` exists. `HOMEBREW_TAP_TOKEN` secret: a fine-grained
  token with Contents read and write on that repository only. Users run `brew trust conghai20/tap`
  (Homebrew 7 refuses an untrusted tap), then `brew install conghai20/tap/haryx` or
  `brew install --cask conghai20/tap/haryx`.

## Local builds

```sh
cd cli && cargo build --release -p haryx                  # binary
scripts/release/package.sh aarch64-apple-darwin cli/target/release/haryx   # release tarball
(cd packaging/pypi && uvx maturin build --release)         # wheel
(cd packaging/npm && npm pack)                             # npm tarball
apps/macos/scripts/package-dmg.sh                          # DMG (ad-hoc signed)
scripts/test-install.sh                                    # offline tests for the curl installer
```

`haryx`, both apps (through `haryx upgrade --check`), the landing page and the install scripts look the
latest release up at `https://haryx.wecoap.com/api/v1/releases/latest`. The API asks GitHub and keeps
the answer for 10 minutes, so a published release reaches them within that; the files still download
from the GitHub release.
