# shellcheck shell=bash
# Sourced by the choice and by the watch: what the run's own token can say about our Mac. Whether a
# runner is online it cannot say.

api=${GITHUB_API_URL:-https://api.github.com}/repos/${GITHUB_REPOSITORY:-}/actions

ask() {
  curl -sSf --max-time 15 -H "Accept: application/vnd.github+json" -H "Authorization: Bearer ${GH_TOKEN:-}" "$@"
}

# With `pipefail`. The jobs our Mac has or is to have, `RUN STATUS NAME` each. Fails when one answer does not come.
mac_jobs() {
  local status some runs='' run jobs
  # A run with a job at work is still called `queued` while others of its jobs wait.
  for status in in_progress queued; do
    some=$(ask "$api/workflows/ci.yml/runs?status=$status&per_page=100" | jq -r '.workflow_runs[].id') || return 1
    runs+=" $some"
  done
  for run in $runs; do
    jobs=$(ask "$api/runs/$run/jobs?per_page=100" | jq -r --arg label "$MAC_RUNNER_LABEL" \
      '.jobs[] | select(.status != "completed" and any(.labels[]; . == $label)) | "\(.run_id) \(.status) \(.name)"') || return 1
    [[ -z $jobs ]] || echo "$jobs"
  done
}
