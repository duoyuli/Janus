#!/usr/bin/env bash
# Builds Janus.app (the native workbench with the Janus server inside) and Janus-Installer-macOS-<version>.dmg into dist/. Used by `just app` / `just dmg` and by the
# release workflow.
#
#   frontend/macos/scripts/package.sh [--version 2026.11.01] [--no-dmg] [--no-sign]
#
# Janus.app is for Apple silicon only and is built on an Apple silicon Mac. Node.js (NODE_VERSION,
# an official nodejs.org build checked against its SHASUMS256.txt) goes into
# Contents/Resources/node, so the runtimes need no Node on the Mac.
#
# This half builds the app; sign-app.sh signs it and makes the DMG and the update parts. A release stops
# between the two (--no-sign), so that nothing the build runs is on a machine with the certificate.
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
# Node.js for the runtimes: an LTS release of at least 22.19 (the minimum Janus accepts).
NODE_VERSION="${NODE_VERSION:-24.22.0}"
version=""
sign=1
sign_args=()
while [ $# -gt 0 ]; do
  case "$1" in
    --version) version="${2#v}"; shift 2 ;;
    --no-dmg) sign_args=(--no-dmg); shift ;;
    --no-sign) sign=0; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
[ "$(uname -m)" = arm64 ] || { echo "Janus.app 只支持 Apple 芯片，请在 Apple 芯片的 Mac 上打包" >&2; exit 1; }
# Only a release (given its version) updates itself from GitHub: a local build would otherwise
# replace itself with the latest release the first time it runs outside a test.
update_repo=""
[ -n "$version" ] && update_repo="duoyuli/Janus"
[ -n "$version" ] || version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/backend/Cargo.toml" | head -1)"
build="$(git -C "$root" rev-list --count HEAD 2>/dev/null || echo 1)"

out="$root/dist"
work="$out/work"
rm -rf "$work" "$out/Janus.app"
mkdir -p "$work"

# The server and the app do not depend on each other: build them side by side, each into its own
# log, shown when it fails (and its last line when it does not).
echo "==> Janus server (Rust) and Janus app (SwiftUI)"
# The secret Janus signs in to GitHub with (`steward::connectors::oauth`) goes in with the last file alone: the
# programs that others' code runs as it is compiled are not beside it.
secret="${JANUS_GITHUB_CLIENT_SECRET:-}"
unset JANUS_GITHUB_CLIENT_SECRET
(
  cd "$root/backend"
  export JANUS_VERSION="$version"
  cargo build --release --locked
  [ -z "$secret" ] || JANUS_GITHUB_CLIENT_SECRET="$secret" cargo build --release --locked
) >"$work/server.log" 2>&1 &
server=$!
(cd "$root/frontend/macos" && swift build -c release) >"$work/app.log" 2>&1 &
app=$!
failed=0
for part in server app; do
  if [ "$part" = server ]; then pid=$server; else pid=$app; fi
  if wait "$pid"; then
    tail -n 1 "$work/$part.log"
  else
    echo "==> Janus $part failed to build:" >&2
    cat "$work/$part.log" >&2
    failed=1
  fi
done
[ "$failed" = 0 ] || exit 1
cp "$root/backend/target/release/janus" "$work/janus-server"
cp "$root/backend/target/release/janus-code-mode" "$root/backend/target/release/janus-file-text" "$work/"
bin_dir="$(cd "$root/frontend/macos" && swift build -c release --show-bin-path)"

echo "==> Node.js $NODE_VERSION"
cache="$out/cache"
mkdir -p "$cache"
sums="$cache/node-v$NODE_VERSION-SHASUMS256.txt"
[ -s "$sums" ] || curl -fsSL -o "$sums" "https://nodejs.org/dist/v$NODE_VERSION/SHASUMS256.txt"
tgz="node-v$NODE_VERSION-darwin-arm64.tar.gz"
if [ ! -s "$cache/$tgz" ]; then
  curl -fsSL -o "$cache/$tgz.part" "https://nodejs.org/dist/v$NODE_VERSION/$tgz"
  mv -f "$cache/$tgz.part" "$cache/$tgz"
fi
want="$(awk -v f="$tgz" '$2 == f { print $1 }' "$sums")"
got="$(shasum -a 256 "$cache/$tgz" | awk '{ print $1 }')"
[ -n "$want" ] && [ "$want" = "$got" ] || { echo "Node.js 校验失败：$tgz" >&2; rm -f "$cache/$tgz"; exit 1; }
mkdir -p "$work/node-dist"
tar -xzf "$cache/$tgz" -C "$work/node-dist" --strip-components 1
# Only what the runtimes use: node, npm and npx (no headers, docs or corepack).
node_dir="$work/node"
mkdir -p "$node_dir/bin" "$node_dir/lib/node_modules"
cp "$work/node-dist/bin/node" "$node_dir/bin/node"
cp -R "$work/node-dist/lib/node_modules/npm" "$node_dir/lib/node_modules/"
cp "$work/node-dist/LICENSE" "$node_dir/LICENSE"
ln -s ../lib/node_modules/npm/bin/npm-cli.js "$node_dir/bin/npm"
ln -s ../lib/node_modules/npm/bin/npx-cli.js "$node_dir/bin/npx"
"$node_dir/bin/node" --version
PATH="$node_dir/bin:/usr/bin:/bin" "$node_dir/bin/npm" --version

echo "==> Icon"
swift "$root/frontend/macos/scripts/make-icon.swift" "$work/AppIcon.iconset"
iconutil -c icns -o "$work/AppIcon.icns" "$work/AppIcon.iconset"

# What the bundled Node.js is, file by file: an update downloads Node.js only when this changes.
node_hash="$(cd "$node_dir" && {
  find . -type f -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256
  find . -type l | LC_ALL=C sort | while read -r l; do echo "link $l $(readlink "$l")"; done
} | shasum -a 256 | cut -c1-64)"

echo "==> Janus.app $version ($build)"
app="$out/Janus.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin_dir/Janus" "$app/Contents/MacOS/Janus"
cp "$work/janus-server" "$app/Contents/MacOS/janus-server"
# The server starts its helpers from beside itself.
cp "$work/janus-code-mode" "$work/janus-file-text" "$app/Contents/MacOS/"
cp "$bin_dir/janus-apple" "$app/Contents/MacOS/janus-apple"
cp "$work/AppIcon.icns" "$app/Contents/Resources/AppIcon.icns"
cp -R "$root/frontend/macos/Sources/JanusBase/"*.lproj "$app/Contents/Resources/"
cp -R "$root/frontend/macos/Sources/JanusState/Tour" "$app/Contents/Resources/Tour"
cp -R "$root/frontend/macos/Sources/JanusDesign/AgentLogos" "$app/Contents/Resources/AgentLogos"
cp -R "$root/frontend/macos/Sources/JanusDesign/CodeLanguages" "$app/Contents/Resources/CodeLanguages"
cp -R "$root/frontend/macos/Sources/JanusDesign/Fonts" "$app/Contents/Resources/Fonts"
cp -R "$node_dir" "$app/Contents/Resources/node"
sed -e "s/__VERSION__/$version/" -e "s/__BUILD__/$build/" -e "s#__UPDATE_REPO__#$update_repo#" "$root/frontend/macos/Info.plist" >"$app/Contents/Info.plist"
printf 'APPL????' >"$app/Contents/PkgInfo"
printf '{"version":"%s","node":"%s"}\n' "$version" "$node_hash" >"$app/Contents/Resources/update-parts.json"
# What this version changed, for Settings › 通用; a local build's version has no section and gets no file.
notes="$(python3 -I "$root/.github/scripts/release_notes.py" "$version")"
if [ -n "$notes" ]; then printf '%s\n' "$notes" >"$app/Contents/Resources/release-notes.md"; fi
"$app/Contents/MacOS/janus-server" --version
rm -rf "$work"
echo "$app"
[ "$sign" = 1 ] || exit 0
exec "$root/frontend/macos/scripts/sign-app.sh" "${sign_args[@]+"${sign_args[@]}"}"
