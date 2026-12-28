#!/usr/bin/env bash
# `just mark-tested`: runs the tests a release needs on the commit checked out here, and once all of them
# passed gives the commit the status `janus/tested`, the one thing a release asks for (release-tested.sh).
#
#   mark-tested.sh                 just lint, just test and just test-mac
#   mark-tested.sh --e2e [args …]  just e2e with those arguments, which runs the three and more
#
# The commit has to be on GitHub already, on any branch, and the working tree clean before and after: what
# was tested is what the mark is on.
# @project-doc docs/operations/20261228-release_flow.md#tested
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
repo="${GITHUB_REPOSITORY:-duoyuli/Janus}"
sha="$(git rev-parse HEAD)"
clean() {
  [ "$(git rev-parse HEAD)" = "$sha" ] || { echo "测试时换了提交，不打标记" >&2; exit 1; }
  [ -z "$(git status --porcelain --untracked-files=all)" ] || { echo "工作区有没提交的改动，不打标记：" >&2; git status --short >&2; exit 1; }
}
case "${1:-}" in
  "") tests=("just lint" "just test" "just test-mac") ;;
  --e2e) shift; tests=("just e2e${*:+ $*}") ;;
  *) echo "用法：just mark-tested [--e2e [just e2e 的参数]]" >&2; exit 2 ;;
esac
clean
gh api "repos/$repo/commits/$sha" --jq .sha >/dev/null || { echo "GitHub 上还没有提交 ${sha}：先推送它所在的分支" >&2; exit 1; }
# What an e2e run hands its steps: a program built from another commit must not stand in for this one's.
unset JANUS_SERVER_BUILT JANUS_APP_BUILT
for one in "${tests[@]}"; do
  echo "==> $one"
  # shellcheck disable=SC2086
  $one || { echo "$one 没有通过，不打标记" >&2; exit 1; }
done
clean
said="$(printf '%s、' "${tests[@]}")"
said="${said%、}"
said="${said:0:100} 通过" # GitHub takes 140
gh api -X POST "repos/$repo/statuses/$sha" -f state=success -f context=janus/tested -f "description=$said" --jq .state >/dev/null
echo "已标记 ${sha}：$said"
