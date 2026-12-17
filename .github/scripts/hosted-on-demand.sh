# Sourced by ci-macos.sh and release-package.sh: a Mac job waits for the local runner alone, and
# GitHub's Mac is used only when that runner has not picked the job up because it is offline. Then
# the caller starts a run of its own workflow with leg=hosted. A local runner that is busy (packaging
# a release, testing another commit) is not offline: its job waits however long the queue takes.
# See docs/decisions/20261217-ci_hosted_on_demand.md and docs/operations/20261101-ci_release.md#local_runner.
#
# Needs GH_TOKEN and the GITHUB_* variables of the run.
# HOSTED_WAIT_LOCAL: seconds into the run before GitHub's Mac may be asked for (600).

# A GitHub API call through a jq filter; tried again when it fails (a reset connection once failed a
# whole release).
api() {
  local i
  for i in 1 2 3; do
    gh api "repos/${GITHUB_REPOSITORY}/$1" --jq "$2" && return 0
    echo "Calling the GitHub API (${1%%\?*}) failed (try ${i} of 3)" >&2
    sleep $((i * 3))
  done
  return 1
}

# When this attempt of this run started, in seconds since the epoch (a rerun starts the clock again).
run_began() {
  date -d "$(api "actions/runs/${GITHUB_RUN_ID}" .run_started_at)" +%s
}

# Whether a job of this repository, of any workflow, is running on the local runner. Read from the
# newest 100 runs, not GitHub's status filter: its index can lag a new run by minutes. The oldest
# running run is read first (it most likely holds the runner) and the search stops at the first
# job found. A failed call counts as busy, so that an API hiccup never starts GitHub's Mac.
local_runner_busy() {
  local runs run jobs
  runs="$(api "actions/runs?per_page=100" '[.workflow_runs[] | select(.status == "in_progress") | .id] | reverse | .[]')" || return 0
  for run in $runs; do
    jobs="$(api "actions/runs/${run}/jobs?per_page=100" '.jobs[] | select(.status == "in_progress" and (.labels | index("janus-local"))) | .id')" || return 0
    [ -z "$jobs" ] || return 0
  done
  return 1
}

# Called once per round while a job waits in the local runner's queue, with the time the run began.
# Succeeds once the run is HOSTED_WAIT_LOCAL seconds old and the local runner ran nothing on two
# rounds in a row: an online runner that is free picks a queued job up within seconds, so a job
# that still waits then has no runner to go to. A runner found busy is not asked about again for
# two minutes: every waiting run of CI and Release asks, and they share the repository's API quota
# (1000 calls an hour for GITHUB_TOKEN).
idle_rounds=0 busy_until=0
local_runner_offline() {
  local now
  now="$(date +%s)"
  [ $((now - $1)) -ge "${HOSTED_WAIT_LOCAL:-600}" ] && [ "$now" -ge "$busy_until" ] || return 1
  if local_runner_busy; then
    idle_rounds=0 busy_until=$((now + 120))
    return 1
  fi
  idle_rounds=$((idle_rounds + 1))
  [ "$idle_rounds" -ge 2 ]
}

# Starts workflow $1 on ref $2 with the inputs that follow (name=value) and prints the new run's id,
# which the dispatch call returns when asked to. Called once and not retried: a call that failed may
# still have started the run, and a second one would build the same commit twice.
start_hosted() {
  local workflow="$1" ref="$2" input id
  shift 2
  local args=(-X POST "repos/${GITHUB_REPOSITORY}/actions/workflows/${workflow}/dispatches"
    -f ref="$ref" -F return_run_details=true --jq .workflow_run_id)
  for input in "$@"; do args+=(-f "inputs[${input%%=*}]=${input#*=}"); done
  id="$(gh api "${args[@]}")" || return 1
  [ -n "$id" ] || { echo "Starting ${workflow} returned no run id" >&2; return 1; }
  echo "$id"
}
