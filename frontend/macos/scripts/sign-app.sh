#!/usr/bin/env bash
# Signs dist/Janus.app, as package.sh built it, and makes from it what people download: Janus-Installer-macOS-<version>.dmg,
# the update parts Janus-Update-macOS-<version>-app.tar.gz (the bundle without Node.js) and Janus-Update-macOS-<version>-nodejs.tar.gz,
# and the lists of them: Janus-Update-manifest.json (.github/scripts/release_files.py), and update.json for apps of 2026.12.28.1 or before.
#
#   frontend/macos/scripts/sign-app.sh [--no-dmg]
#
# JANUS_SIGN_IDENTITY (a certificate's name or SHA-1 in the keychain, optionally from JANUS_SIGN_KEYCHAIN;
# with-signing-cert.sh sets both) gives every release the same identity, so macOS keeps the app's permissions
# across updates and the in-app updater can check an update comes from the same signer. Without it the app is
# signed ad hoc. Nothing of the app is run here: the certificate is at hand.
# @project-doc docs/operations/20261228-release_flow.md#signing
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
out="$root/dist"
app="$out/Janus.app"
make_dmg=1
while [ $# -gt 0 ]; do
  case "$1" in
    --no-dmg) make_dmg=0; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
version="$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")"
build="$(plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")"
node_hash="$(plutil -extract node raw "$app/Contents/Resources/update-parts.json")"

# Signatures, inner code first.
identity="${JANUS_SIGN_IDENTITY:--}"
sign=(codesign --force --sign "$identity")
[ -n "${JANUS_SIGN_KEYCHAIN:-}" ] && sign+=(--keychain "$JANUS_SIGN_KEYCHAIN")
"${sign[@]}" "$app/Contents/MacOS/janus-server"
"${sign[@]}" "$app/Contents/MacOS/janus-code-mode"
"${sign[@]}" "$app/Contents/MacOS/janus-file-text"
"${sign[@]}" "$app/Contents/MacOS/janus-apple"
"${sign[@]}" "$app"
codesign --verify --deep --strict "$app"
codesign -dr - "$app" 2>&1 | sed -n 's/^designated => /==> designated requirement: /p'

echo "==> Update parts"
# No AppleDouble files or extended attributes: the parts unpack to exactly the signed files.
export COPYFILE_DISABLE=1
app_part="Janus-Update-macOS-$version-app.tar.gz"
node_part="Janus-Update-macOS-$version-nodejs.tar.gz"
tar --no-mac-metadata -czf "$out/$app_part" -C "$out" --exclude 'Janus.app/Contents/Resources/node' Janus.app
tar --no-mac-metadata -czf "$out/$node_part" -C "$app/Contents/Resources" node
part_json() { # name file content
  printf '{"name":"%s","file":"%s","sha256":"%s","size":%s,"content":"%s"}' "$1" "$2" \
    "$(shasum -a 256 "$out/$2" | cut -c1-64)" "$(stat -f %z "$out/$2")" "$3"
}
# The oldest macOS: the same as `platforms` in Package.swift, which says why.
printf '{"version":"%s","build":%s,"minimumSystemVersion":"15.0","parts":[%s,%s]}\n' "$version" "$build" \
  "$(part_json app "$app_part" "$version")" "$(part_json node "$node_part" "$node_hash")" >"$out/update.json"
cat "$out/update.json"

if [ "$make_dmg" = 1 ]; then
  echo "==> Janus-Installer-macOS-$version.dmg"
  stage="$out/dmg"
  rm -rf "$stage"
  mkdir -p "$stage"
  cp -R "$app" "$stage/"
  ln -s /Applications "$stage/Applications"
  dmg="$out/Janus-Installer-macOS-$version.dmg"
  rm -f "$dmg"
  # hdiutil now and then fails with "Resource busy" on CI machines; try again.
  for i in 1 2 3; do
    hdiutil create -quiet -volname "Janus $version" -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$dmg" && break
    [ "$i" = 3 ] && exit 1
    sleep 5
  done
  rm -rf "$stage"
  python3 -I "$root/.github/scripts/release_files.py" mac "$out"
  echo "$dmg"
fi
echo "$app"
