#!/usr/bin/env bash
# Waits for a release's package and downloads it into dist/, for the `publish` job of the run a
# pushed tag started. The package comes from that run's dmg job on the local runner; when the job
# still waits 10 minutes into the run and the local runner is offline (hosted-on-demand.sh), this
# starts a run of the same workflow for the tag on GitHub's Mac (leg=hosted) and takes the package
# from whichever run has it first. See docs/decisions/20261203-release_hosted_on_demand.md and
# docs/operations/20261101-ci_release.md#release.
#
# Usage: release-package.sh   (needs GH_TOKEN with actions: write, and the GITHUB_* variables of the run)
# Writes `run=<id of the run the package came from>` to $GITHUB_OUTPUT.
set -euo pipefail
. "$(dirname "$0")/hosted-on-demand.sh"
repo="$GITHUB_REPOSITORY" name="Janus-${GITHUB_REF_NAME#v}"
# Whether run $1 has uploaded the package (a failed API call counts as not yet).
packaged() {
  local n
  n="$(api "actions/runs/$1/artifacts?per_page=100" "[.artifacts[] | select(.name == \"${name}\" and (.expired | not))] | length" || echo 0)"
  [ "${n:-0}" -gt 0 ]
}
began="$(run_began)"
hosted=""
# Every 20 seconds for 50 minutes: the local runner's 10, then GitHub's queue and its build.
for _ in $(seq 1 150); do
  for run in "$GITHUB_RUN_ID" $hosted; do
    # Listed is not yet downloadable: right after the upload GitHub can answer 404, so a failed
    # download is tried again on the next round.
    if packaged "$run" && gh run download "$run" --repo "$repo" --name "$name" --dir dist; then
      ls dist
      echo "The package comes from ${GITHUB_SERVER_URL}/${repo}/actions/runs/${run}"
      echo "run=${run}" >>"$GITHUB_OUTPUT"
      exit 0
    fi
  done
  # This run's own dmg job, on the local runner. Once it ran and failed, nothing else is tried: the
  # hosted machine would build the same commit.
  mine="$(api "actions/runs/${GITHUB_RUN_ID}/jobs?per_page=100" '.jobs[] | select(.name | startswith("Build Janus.dmg")) | "\(.status) \(.conclusion)"' || true)"
  case "$mine" in
    "completed failure" | "completed cancelled" | "completed timed_out")
      echo "Building Janus.dmg on the local runner ended with ${mine#completed }: see the dmg job of this run."
      exit 1
      ;;
  esac
  if [ -z "$hosted" ] && [ -n "$mine" ] && [ "${mine%% *}" != in_progress ] && [ "${mine%% *}" != completed ] &&
    local_runner_offline "$began"; then
    echo "The local runner has not picked up the dmg job in $((${HOSTED_WAIT_LOCAL:-600} / 60)) minutes and runs nothing: packaging on GitHub's Mac in a run of its own."
    hosted="$(start_hosted release.yml "$GITHUB_REF_NAME" version="${GITHUB_REF_NAME#v}" leg=hosted)"
    echo "Packaging on GitHub's Mac: ${GITHUB_SERVER_URL}/${repo}/actions/runs/${hosted}"
  fi
  if [ -n "$hosted" ]; then
    theirs="$(api "actions/runs/${hosted}" '"\(.status) \(.conclusion)"' || true)"
    case "$theirs" in
      "completed success") ;;
      completed*)
        echo "Packaging on GitHub's Mac ended with ${theirs#completed }: ${GITHUB_SERVER_URL}/${repo}/actions/runs/${hosted}"
        exit 1
        ;;
    esac
  fi
  sleep 20
done
echo "No package ${name} within 50 minutes."
exit 1
