#!/usr/bin/env bash
# Whether the commit checked out here may go out as a tag from the maintainer's own Mac: what the workflows ask before they pack,
# and that it is the tag's commit, which a workflow has anyway. release-mac.sh and release_windows.py ask it.
#
#   release-ready.sh <tag>   (needs a signed-in gh)
#
# @project-doc docs/operations/20261229-release_local.md#release_checks
set -euo pipefail

scripts="$(cd "$(dirname "$0")" && pwd)"
export GITHUB_REPOSITORY="${GITHUB_REPOSITORY:-duoyuli/Janus}"
tag="$1"
sha="$(git rev-parse HEAD)"
at="$(gh api "repos/$GITHUB_REPOSITORY/commits/refs%2Ftags%2F$tag" --jq .sha)" || { echo "GitHub 上没有标签 $tag" >&2; exit 1; }
[ "$at" = "$sha" ] || { echo "这里检出的不是 $tag 的提交：先 git checkout $tag" >&2; exit 1; }
"$scripts/release-channel.sh" "$tag" "$sha"
"$scripts/publish_release.py" notes "$tag"
"$scripts/release-tested.sh" "$sha"
