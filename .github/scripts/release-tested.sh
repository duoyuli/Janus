#!/usr/bin/env bash
# Whether a commit was tested, which is all a release asks before it is published: the commit status
# `janus/tested` on it is `success`. mark-tested.sh puts it there after the tests passed on the maintainer's
# Mac; CI does too, at the end of its run (ci.yml, `tested`), as long as it runs them.
#
#   release-tested.sh <commit> [--wait <minutes>]   (needs GH_TOKEN or a signed-in gh)
#
# --wait asks again until it is there. A `failure` ends the wait.
# @project-doc docs/operations/20261228-release_flow.md#tested
set -euo pipefail

sha="$1"
wait=0
[ "${2:-}" != --wait ] || wait="$3"
repo="${GITHUB_REPOSITORY:-duoyuli/Janus}"
end=$((SECONDS + wait * 60))
said=""
while :; do
  # The newest one of each name. A call that fails is no answer; it is made again.
  if now="$(gh api "repos/$repo/commits/$sha/status?per_page=100" --jq '[.statuses[] | select(.context == "janus/tested") | "\(.state) \(.description // "")"] | first // "none"')"; then :; else now="unknown"; fi
  case "$now" in
    success*) echo "提交 $sha 测过了：${now#success }"; exit 0 ;;
    failure* | error*) echo "提交 $sha 的测试没有通过：${now#* }。修好后用新的提交发布；偶发失败就重跑测试，通过后再重跑这里失败的任务。" >&2; exit 1 ;;
  esac
  [ "$SECONDS" -lt "$end" ] || break
  [ -n "$said" ] || { said=1; echo "提交 $sha 还没有 janus/tested 标记，最多等 $wait 分钟"; }
  sleep 20
done
if [ "$now" = unknown ]; then echo "问不到提交 $sha 的标记：GitHub 没有回答" >&2; exit 1; fi
echo "提交 $sha 没有 janus/tested 标记，不能发布：在这个提交上运行 just mark-tested，通过后重跑失败的任务。" >&2
exit 1
