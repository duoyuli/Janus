#!/usr/bin/env bash
# Holds what sign-app.sh left in dist/ to what a release is, and writes its SHA256SUMS.txt.
#
#   frontend/macos/scripts/check-release.sh <version> [--trial]
#
# --trial takes any signer: a build to try, which is not published.
set -euo pipefail

# The certificate every release is signed with (its SHA-1, which each published app carries). An app installed
# before takes no update signed with another, so a release signed with one is stopped here.
SIGNER=8d33f46fc46cc39df847279a275a475666365a93

cd "$(dirname "$0")/../../../dist"
version="${1#v}"
trial="${2:-}"
app=Janus.app
[ "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" = "$version" ] || { echo "dist/Janus.app 不是 $version" >&2; exit 1; }
for f in MacOS/Janus MacOS/janus-server MacOS/janus-code-mode MacOS/janus-apple Resources/node/bin/node; do
  [ "$(lipo -archs "$app/Contents/$f")" = arm64 ] || { echo "$f 不是 arm64 的" >&2; exit 1; }
done

ours="=identifier \"io.github.duoyuli.janus\" and certificate leaf = H\"$SIGNER\""
signed() {
  codesign --verify --deep --strict "$1"
  if codesign --verify -R "$ours" "$1" 2>/dev/null; then
    echo "${2}：和已发布的版本是同一个签名身份"
  elif [ "$trial" = --trial ]; then
    echo "${2}：签名有效，但不是发布用的身份（试打包）"
  else
    echo "${2}：不是发布用的签名身份，已经装上的 Janus 会拒绝它" >&2
    exit 1
  fi
}
signed "$app" "应用"
# On an Intel Mac, where a release is signed, they do not run; package.sh ran them where they were built.
if [ "$(uname -m)" = arm64 ]; then
  [ "$("$app/Contents/MacOS/janus-server" --version)" = "janus $version" ] || { echo "服务说自己不是 $version" >&2; exit 1; }
  "$app/Contents/Resources/node/bin/node" --version
fi
# The update parts put back together are the same signed app (what the in-app updater does).
t="$(mktemp -d)"
trap 'rm -rf "$t"' EXIT
tar -xzf "Janus-$version-app.tar.gz" -C "$t"
tar -xzf "Janus-$version-node.tar.gz" -C "$t/Janus.app/Contents/Resources"
signed "$t/Janus.app" "拼回来的更新"

# Bare file names, so `shasum -a 256 -c SHA256SUMS.txt` works next to the download.
shasum -a 256 "Janus-$version.dmg" "Janus-$version-app.tar.gz" "Janus-$version-node.tar.gz" update.json | tee SHA256SUMS.txt
