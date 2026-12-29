#!/usr/bin/env bash
# Runs the failed jobs of a run again if all that stopped it is that GitHub had no machine for a job, for up to 10
# attempts, some two and a half hours. (A run of ci-mac.yml started again this way does not queue: one is all it takes.)
#
#   rerun-unmet.sh <run id>
set -euo pipefail

repo="${GITHUB_REPOSITORY:-duoyuli/Janus}"
run="$1"
attempt="$(gh api "repos/$repo/actions/runs/$run" --jq .run_attempt)"
# A job that never got a machine has no steps and ends as cancelled; so do those a person cancelled in the queue,
# which GitHub tells apart in its note alone.
stopped="$(gh api "repos/$repo/actions/runs/$run/jobs?per_page=100" --jq '.jobs[] | select(.conclusion == "failure" or .conclusion == "cancelled" or .conclusion == "timed_out") | "\(.id) \(.steps | length)"')"
[ -n "$stopped" ] || { echo "没有停下的任务"; exit 0; }
while read -r job steps; do
  if [ "$steps" != 0 ] || ! gh api "repos/$repo/check-runs/$job/annotations" --jq '.[].message' | grep -q "not acquired by Runner"; then
    echo "有任务不是因为没有机器停下的，不自动重跑"
    exit 0
  fi
done <<<"$stopped"
if [ "$attempt" -ge 10 ]; then
  echo "排了 $attempt 次都没有机器：在维护者的 Mac 上运行 just release-mac <标签>" >&2
  exit 1
fi
gh api -X POST "repos/$repo/actions/runs/$run/rerun-failed-jobs" --silent
echo "GitHub 没有分到机器，重新运行（第 $((attempt + 1)) 次）"
