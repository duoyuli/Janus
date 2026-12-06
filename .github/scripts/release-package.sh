#!/usr/bin/env bash
# Waits for a release's package and downloads it into dist/, for the `publish` job of the run a
# pushed tag started. The package comes from that run's dmg job on the local runner; when the job is
# still queued 10 minutes into the run (the local runner is offline), this starts a run of the same
# workflow for the tag on GitHub's Mac (leg=hosted) and takes the package from whichever run has it
# first. See docs/decisions/20261203-release_hosted_on_demand.md and
# docs/operations/20261101-ci_release.md#release.
#
# Usage: release-package.sh   (needs GH_TOKEN with actions: write, and the GITHUB_* variables of the run)
# Writes `run=<id of the run the package came from>` to $GITHUB_OUTPUT.
# RELEASE_WAIT_LOCAL: seconds into the run before the hosted run is started (600).
set -euo pipefail
repo="$GITHUB_REPOSITORY" name="Janus-${GITHUB_REF_NAME#v}"
wait_local="${RELEASE_WAIT_LOCAL:-600}"
api() { gh api "repos/${repo}/$1" --jq "$2"; }
# Whether run $1 has uploaded the package (a failed API call counts as not yet).
packaged() {
  local n
  n="$(api "actions/runs/$1/artifacts?per_page=100" "[.artifacts[] | select(.name == \"${name}\" and (.expired | not))] | length" || echo 0)"
  [ "${n:-0}" -gt 0 ]
}
began="$(date -d "$(api "actions/runs/${GITHUB_RUN_ID}" .run_started_at)" +%s)"
asked="" hosted=""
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
  if [ -z "$asked" ] && [ -n "$mine" ] && [ "${mine%% *}" != in_progress ] && [ "${mine%% *}" != completed ] &&
    [ $(($(date +%s) - began)) -ge "$wait_local" ]; then
    asked="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "The local runner has not picked up the dmg job in $((wait_local / 60)) minutes: packaging on GitHub's Mac in a run of its own."
    gh workflow run release.yml --repo "$repo" --ref "$GITHUB_REF_NAME" -f version="${GITHUB_REF_NAME#v}" -f leg=hosted
  fi
  if [ -n "$asked" ] && [ -z "$hosted" ]; then
    # The run just started, picked by event, commit and time here: `workflow_dispatch` does not
    # return it, and GitHub's filters read an index that can lag a new run by minutes.
    hosted="$(api "actions/workflows/release.yml/runs?per_page=50" "first(.workflow_runs[] | select(.event == \"workflow_dispatch\" and .head_sha == \"${GITHUB_SHA}\" and .created_at >= \"${asked}\")) | .id" || true)"
    [ -z "$hosted" ] || echo "Packaging on GitHub's Mac: ${GITHUB_SERVER_URL}/${repo}/actions/runs/${hosted}"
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
