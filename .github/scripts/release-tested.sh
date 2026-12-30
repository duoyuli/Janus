#!/usr/bin/env bash
# Whether a commit was tested, which a release asks before it packs anything: the commit status `janus/tested` on
# it is `success`. mark_tested.py puts it there, on the word of the reports of the tests.
#
#   release-tested.sh <commit>   (needs GH_TOKEN or a signed-in gh)
#
# @project-doc docs/operations/20261228-release_flow.md#tested
set -euo pipefail

sha="$1"
repo="${GITHUB_REPOSITORY:-duoyuli/Janus}"
for i in 1 2 3; do
  # The newest one of each name. A call that fails is no answer; it is made again.
  if now="$(gh api "repos/$repo/commits/$sha/status?per_page=100" --jq '[.statuses[] | select(.context == "janus/tested") | "\(.state) \(.description // "")"] | first // "none"')"; then
    case "$now" in
      success*) echo "提交 $sha 测过了：${now#success }"; exit 0 ;;
    esac
    echo "提交 $sha 没有 janus/tested 标记，不能发布。在维护者的 Mac 上检出它，跑 just e2e --packaged --real，等 GitHub 上的 Acceptance (Windows) 通过，再用 Mac 的报告打标记（just mark-tested），重跑这个任务。" >&2
    exit 1
  fi
  [ "$i" = 3 ] || sleep 5
done
echo "问不到提交 $sha 的标记：GitHub 没有回答。重跑这个任务。" >&2
exit 1
