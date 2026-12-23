#!/usr/bin/env bash
# What a version changed: its section `## <version>` of CHANGELOG.md, Chinese then English, without
# the heading. Prints nothing when there is no such section (a local build). The release workflow
# puts it into the GitHub release, and package.sh into Janus.app, for Settings › 关于.
#
#   frontend/macos/scripts/release-notes.sh 2026.12.23
# @project-doc docs/operations/20261101-ci_release.md#update_parts
set -euo pipefail
awk -v h="## $1" '
  $0 == h { on = 1; next }
  on && /^## / { exit }
  on { if (!started && $0 == "") next; started = 1; print }
' "$(cd "$(dirname "$0")/../../.." && pwd)/CHANGELOG.md"
