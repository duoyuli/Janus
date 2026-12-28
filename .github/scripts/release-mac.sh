#!/usr/bin/env bash
# `just release-mac <tag>`: packs and publishes the Mac's part of a release from the maintainer's own Mac, for
# when GitHub's Macs do not come. The same scripts as release.yml's, the same files, the same certificate.
#
#   release-mac.sh <tag> [--dry-run]   on the tagged commit, with nothing uncommitted
#
# --dry-run stops before publishing: it asks for no tag on GitHub, no mark and no release certificate.
# The certificate is janus-signing.p12 with janus-signing.password, and the secret Janus signs in to GitHub
# with is github-client-secret, all in ~/.config/janus/signing (JANUS_SIGNING_DIR for a test's own).
# @project-doc docs/operations/20261228-release_flow.md#release_mac
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
export GITHUB_REPOSITORY="${GITHUB_REPOSITORY:-duoyuli/Janus}"
tag="${1:?用法：just release-mac <标签> [--dry-run]}"
dry="${2:-}"
[ -z "$dry" ] || [ "$dry" = --dry-run ] || { echo "不认识的参数 $dry" >&2; exit 2; }
version="${tag#v}"
dir="${JANUS_SIGNING_DIR:-$HOME/.config/janus/signing}"
sha="$(git rev-parse HEAD)"
[ -z "$(git status --porcelain --untracked-files=all)" ] || { echo "工作区有没提交的改动，不能打包发布" >&2; exit 1; }

# All that can stop it comes before the build.
trial=--trial
if [ -z "$dry" ]; then
  trial=""
  at="$(gh api "repos/$GITHUB_REPOSITORY/commits/refs%2Ftags%2F$tag" --jq .sha)" || { echo "GitHub 上没有标签 $tag" >&2; exit 1; }
  [ "$at" = "$sha" ] || { echo "这里检出的不是 $tag 的提交：先 git checkout $tag" >&2; exit 1; }
  .github/scripts/release-channel.sh "$tag" "$sha"
  .github/scripts/publish_release.py notes "$tag"
  .github/scripts/publish_release.py unpublished "$tag"
  .github/scripts/release-tested.sh "$sha"
fi
for f in janus-signing.p12 janus-signing.password; do
  [ -r "$dir/$f" ] || { echo "签名目录里没有 $f" >&2; exit 1; }
done
secret="${JANUS_GITHUB_CLIENT_SECRET:-}"
if [ -z "$secret" ] && [ -r "$dir/github-client-secret" ]; then secret="$(cat "$dir/github-client-secret")"; fi
[ -n "$secret" ] || [ -n "$dry" ] || { echo "没有登录 GitHub 用的密钥：设 JANUS_GITHUB_CLIENT_SECRET，或放进签名目录的 github-client-secret" >&2; exit 1; }

JANUS_GITHUB_CLIENT_SECRET="$secret" frontend/macos/scripts/package.sh --version "$version" --no-sign
MACOS_SIGNING_P12="$(base64 <"$dir/janus-signing.p12")" MACOS_SIGNING_PASSWORD="$(cat "$dir/janus-signing.password")" \
  frontend/macos/scripts/with-signing-cert.sh frontend/macos/scripts/sign-app.sh
frontend/macos/scripts/check-release.sh "$version" $trial
if [ -n "$dry" ]; then echo "打好了，在 dist/，没有发布"; exit 0; fi
.github/scripts/publish_release.py mac dist "$tag"
