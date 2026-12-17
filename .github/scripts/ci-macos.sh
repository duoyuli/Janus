#!/usr/bin/env bash
# CI's macOS app on the local runner, and on GitHub's Mac only when that runner is offline
# (hosted-on-demand.sh). See docs/decisions/20261217-ci_hosted_on_demand.md and
# docs/operations/20261101-ci_release.md#local_runner. Needs GH_TOKEN (actions: write to start a run).
#
# ci-macos.sh answer <fallback: true|false>
#   For the job "CI result": the answer of this run's job "macOS app (local)" on the maintainer's Mac
#   ("macOS app (hosted)" on GitHub's Mac in a pull request). With fallback=true, when the local job
#   still waits 10 minutes into the run and the local runner is offline, this starts a run of CI for
#   the same commit on GitHub's Mac alone (leg=hosted) and takes the answer of whichever finishes
#   first; a local job that has started wins over the hosted run. Writes `close=true` to
#   $GITHUB_OUTPUT when the answer came while this run's own job still waits (tested on GitHub's Mac,
#   or starting that failed): the job "Close this run" then cancels this run, so that the job
#   neither waits in the queue for a day nor tests again when the runner comes back, and
#   `gh run rerun --failed` can start it again.
#
# ci-macos.sh offline
#   For "Close this run" after the other checks failed and the app's answer is not needed: succeeds
#   once this run's macOS job still waits and the local runner is offline, fails as soon as the job
#   has started (the run then ends as it is, failed).
set -euo pipefail
. "$(dirname "$0")/hosted-on-demand.sh"
began="$(run_began)"
hosted=""
url() { echo "${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/actions/runs/$1"; }
# "<status> <conclusion> <name>" of this attempt's macOS job (empty until GitHub lists it).
read_mine() {
  local mine
  mine="$(api "actions/runs/${GITHUB_RUN_ID}/attempts/${GITHUB_RUN_ATTEMPT}/jobs?per_page=100" \
    '.jobs[] | select(.name | startswith("macOS app (")) | "\(.status) \(.conclusion) \(.name)"' || true)"
  read -r status conclusion name <<<"$mine" || true
}
waiting() { [ -n "$status" ] && [ "$status" != in_progress ] && [ "$status" != completed ]; }

# Every 30 seconds for up to 5 hours: a local runner that is busy can have a long queue (pushes do
# not cancel each other), and it is online, so its turn comes.
if [ "$1" = offline ]; then
  for _ in $(seq 1 600); do
    read_mine
    if [ -n "$status" ] && ! waiting; then
      echo "${name} has started on the local runner: the run ends as it is."
      exit 1
    fi
    if waiting && local_runner_offline "$began"; then
      echo "${name} waits for an offline local runner, and the answer is already known: closing this run."
      exit 0
    fi
    sleep 30
  done
  exit 0
fi

fallback="$2"
for _ in $(seq 1 600); do
  read_mine
  if [ "$status" = completed ]; then
    if [ -n "$hosted" ]; then gh run cancel "$hosted" --repo "$GITHUB_REPOSITORY" || true; fi
    [ "$conclusion" = success ] || { echo "${name} ended with ${conclusion}."; exit 1; }
    echo "The app's tests passed on ${name}."
    exit 0
  fi
  if [ -n "$hosted" ] && [ "$status" = in_progress ]; then
    # The local runner came back and tests this commit: its answer is the one from the machine the
    # releases are built on.
    echo "The local runner has picked up ${name}: waiting for it, not for GitHub's Mac."
    gh run cancel "$hosted" --repo "$GITHUB_REPOSITORY" || true
    hosted=""
  elif [ -n "$hosted" ]; then
    theirs="$(api "actions/runs/${hosted}" '"\(.status) \(.conclusion)"' || true)"
    case "$theirs" in
      completed*)
        echo "close=true" >>"$GITHUB_OUTPUT"
        [ "$theirs" = "completed success" ] || { echo "Testing on GitHub's Mac ended with ${theirs#completed }: $(url "$hosted")"; exit 1; }
        echo "The app's tests passed on GitHub's Mac: $(url "$hosted")"
        exit 0
        ;;
    esac
  elif [ "$fallback" = true ] && waiting && local_runner_offline "$began"; then
    echo "The local runner has not picked up ${name} in $((${HOSTED_WAIT_LOCAL:-600} / 60)) minutes and runs nothing: testing on GitHub's Mac in a run of its own."
    hosted="$(start_hosted ci.yml "$GITHUB_REF_NAME" leg=hosted sha="$GITHUB_SHA")" || {
      echo "Starting CI on GitHub's Mac failed: this run is closed, rerun it (gh run rerun ${GITHUB_RUN_ID} --failed)."
      echo "close=true" >>"$GITHUB_OUTPUT"
      exit 1
    }
    echo "Testing on GitHub's Mac: $(url "$hosted")"
  fi
  sleep 30
done
echo "The app's tests did not finish within 5 hours."
if [ -n "$hosted" ] || waiting; then echo "close=true" >>"$GITHUB_OUTPUT"; fi
exit 1
