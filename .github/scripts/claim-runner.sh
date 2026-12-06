#!/usr/bin/env bash
# Decides whether this leg of CI's macOS job does the work. That job has two legs from one
# definition: `local` on the maintainer's own Mac and `hosted` on GitHub's runner
# (docs/operations/20261101-ci_release.md#local_runner). The local runner picks a job up in
# seconds, while GitHub's arm64 Macs often queue for minutes, so the local leg goes first and the
# hosted one is the fallback for when the local runner is offline:
#
#   local   works at once, unless the hosted leg has already taken the job over (its step named
#           "Take over"): the local runner came back online after the hosted machine did the work.
#   hosted  stands down only when the local leg is doing the work or did it: it is running, its
#           step "Test" succeeded, or it failed. Otherwise it takes the job over (the step "Take
#           over"): the local runner is offline, the run has no local leg (pull requests), or the
#           local leg ended without testing because it had stood down.
#
# The last case is a rerun of failed jobs: a job that is not rerun keeps its steps from the earlier
# attempt and shows up in the new attempt's listing as it ended. When the hosted leg took over and
# failed, the local leg had stood down and ended "success" without testing; the rerun hosted leg
# must not take that success for the local leg's tests (run 47681007155, attempts 2 and 3).
#
# The legs stand down on different conditions, so they never both stand down; at worst both work
# (the hosted machine arrives in the moment the local leg starts), which only repeats the work.
#
# Usage: claim-runner.sh <hosted|local> <name of the other leg's job>   (needs GH_TOKEN)
# Writes `work=true|false` to $GITHUB_OUTPUT; every later step of the job runs only when it is true.
set -euo pipefail
me="$1" other="$2"
# The jobs of this attempt of this run, through a jq filter; tried again when the API call fails
# (a reset connection once failed a whole release).
jobs() {
  local i
  for i in 1 2 3 4 5; do
    gh api "repos/${GITHUB_REPOSITORY}/actions/runs/${GITHUB_RUN_ID}/attempts/${GITHUB_RUN_ATTEMPT}/jobs?per_page=100" --jq "$1" && return 0
    echo "Reading this run's jobs failed (try ${i} of 5)" >&2
    sleep $((i * 3))
  done
  return 1
}
work=true
if [ "$me" = local ]; then
  took="$(jobs ".jobs[] | select(.name == \"${other}\") | .steps[]? | select(.name == \"Take over\" and .conclusion == \"success\") | .name")"
  if [ -n "$took" ]; then
    echo "A hosted machine took this job over while the local runner was offline: nothing to do here."
    work=false
  else
    echo "The local runner does the job."
  fi
else
  # "<status> <conclusion> tested=<whether its step Test succeeded>"
  state="$(jobs ".jobs[] | select(.name == \"${other}\") | \"\(.status) \(.conclusion) tested=\([.steps[]? | select(.name == \"Test\" and .conclusion == \"success\")] | length > 0)\"")"
  case "$state" in
    in_progress*|"completed success tested=true"|"completed failure "*)
      echo "The local runner has the job (${state}): the hosted machine stands down."
      work=false
      ;;
    *)
      echo "The local runner has not tested this commit (${state:-this run has no local leg}): the hosted machine takes the job over."
      ;;
  esac
fi
echo "work=${work}" >>"$GITHUB_OUTPUT"
