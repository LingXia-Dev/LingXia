# shellcheck shell=bash
# Sourced by the plan and by the watch, after rules.sh: what the run's own token can say about our
# Mac. Whether a runner is online it cannot say.

api=${GITHUB_API_URL:-https://api.github.com}/repos/${GITHUB_REPOSITORY:-}/actions

ask() {
  curl -sSf --max-time 15 -H "Accept: application/vnd.github+json" -H "Authorization: Bearer ${GH_TOKEN:-}" "$@"
}

# FILTER WORKFLOWS: the filter over the jobs of each run of them that is not done. Fails when one answer does not come.
active_jobs() {
  local status workflow some runs='' run answer
  # A run with a job at work is still called `queued` while others of its jobs wait.
  for workflow in $2; do
    for status in in_progress queued; do
      some=$(set -o pipefail; ask "$api/workflows/$workflow/runs?status=$status&per_page=100" | jq -r '.workflow_runs[].id') || return 1
      runs+=" $some"
    done
  done
  for run in $runs; do
    answer=$(set -o pipefail; ask "$api/runs/$run/jobs?per_page=100" | jq -r --arg label "$MAC_RUNNER_LABEL" --arg table "$MAC_JOBS" "$1") || return 1
    [[ -z $answer ]] || echo "$answer"
  done
}

# The jobs our Mac works on.
mac_busy() {
  # shellcheck disable=SC2016
  active_jobs '.jobs[] | select(.status == "in_progress" and any(.labels[]; . == $label)) | "\(.run_id) \(.name)"' \
    'ci.yml sdk-release.yml'
}

# The minutes of work that runs have planned for our Mac and it has not done. A run's plan is the
# name of its watch: a job that waits for another one is not in GitHub's list yet.
mac_backlog() {
  local rows
  # shellcheck disable=SC2016
  rows=$(active_jobs '
    ($table | split("\n") | map(capture("^(?<job>\\S+) (?<minutes>\\d+) (?<name>.*)$")) | INDEX(.job)) as $known
    | .jobs as $jobs
    | $jobs[] | select(.name | startswith("Our Mac: ")) | . as $watch
    | .name[9:] | split(" ")[] | $known[.] // empty | . as $planned | (.minutes | tonumber) as $minutes
    | [$jobs[] | select(.name == $planned.name)][0]
    | if . == null then if $watch.status == "completed" then 0 else $minutes end
      elif .status == "completed" or all(.labels[]; . != $label) then 0
      elif .status == "in_progress" then [$minutes - ((now - (.started_at | fromdate)) / 60 | floor), 1] | max
      else $minutes end' ci.yml) || return 1
  awk '{ sum += $1 } END { print sum + 0 }' <<<"$rows"
}
