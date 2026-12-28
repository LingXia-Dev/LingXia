#!/usr/bin/env bash
# Ends a run whose jobs wait for our Mac in vain. GitHub keeps such a job queued for 24 hours,
# `timeout-minutes` does not count the wait, and a queued job cannot be moved to another label.
# .github/workflows/ci-continue.yml then repeats what is not green, on GitHub's machines.
# JOBS: what plan.sh printed.
# RELEASE=1, without JOBS: watches the one job of a release. The run is not ended, `gone=true` is
# printed instead, and the workflow leaves that job out.
# GH_TOKEN: the run's own token with `actions: write`.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=rules.sh
source "$here/rules.sh"
# shellcheck source=github.sh
source "$here/github.sh"

# All runs together have 1000 questions an hour: one a minute about this run, and about the others
# only after our Mac has done nothing for this one for a while.
every=${WATCH_EVERY:-60}
others_after=${WATCH_OTHERS_SECONDS:-90}
gone_limit=${WATCH_GONE_SECONDS:-240}
wait_limit=${WATCH_WAIT_SECONDS:-9000}
run=$api/runs/${GITHUB_RUN_ID:?}
table=$MAC_JOBS
[[ -z ${RELEASE:-} ]] || JOBS=$MAC_RELEASE_JOB table="$MAC_RELEASE_JOB 0 $MAC_RELEASE_NAME"

# By the clock: a slow GitHub must not stretch the limits beyond this job's own.
began=$SECONDS
seen=$SECONDS
while :; do
  # `taken`, `works`, `waits` or `later` (it still waits for another job) for each planned job.
  states=$(set -o pipefail; ask "$run/jobs?per_page=100" | jq -r --arg label "$MAC_RUNNER_LABEL" --arg table "$table" --arg planned "$JOBS" '
    ($planned | split(" ") | map(select(. != ""))) as $planned
    | .jobs as $jobs
    | $table | split("\n")[] | capture("^(?<job>\\S+) \\d+ (?<name>.*)$") | select(.job | IN($planned[])) | .name as $name
    | [$jobs[] | select(.name == $name)][0]
    | "\(if . == null then "later" elif .status == "completed" then "taken"
      elif .status == "in_progress" then "works" else "waits" end) \($name)"' 2>/dev/null) || states=''
  waiting=$(sed -n 's/^waits //p' <<<"$states" | paste -sd, -)
  # Without an answer nothing is known; the last limit still ends this.
  if [[ -z $waiting || $'\n'$states == *$'\n''works '* ]]; then
    seen=$SECONDS
  elif ((SECONDS - seen >= others_after)); then
    busy=$(mac_busy) || busy='unknown'
    [[ -z $busy ]] || seen=$SECONDS
    echo "our Mac works for others: ${busy:-no}"
  fi
  if [[ -n $states && $'\n'$states != *$'\n''waits '* && $'\n'$states != *$'\n''later '* ]]; then
    echo "Our Mac has taken every job planned for it."
    exit 0
  fi
  echo "$((SECONDS - began))s, our Mac last seen $((SECONDS - seen))s ago, waiting: ${waiting:-none}"
  ((SECONDS - seen >= gone_limit || SECONDS - began >= wait_limit)) && break
  sleep "$every"
done

if [[ -n ${RELEASE:-} ]]; then
  echo "Our Mac did not take: $MAC_RELEASE_NAME. The release goes on without it."
  echo "gone=true" >>"$GITHUB_OUTPUT"
  exit 0
fi

# ci-continue.sh knows by this sentence that the run was not cancelled by a person.
echo "::error::Our Mac did not take: ${waiting:-its jobs}. This run is cancelled and goes on by itself on GitHub's machines, or with: gh run rerun $GITHUB_RUN_ID --failed -R $GITHUB_REPOSITORY. If the Mac is off or busy with other builds, \`scripts/ci/mac-runner.sh down HOST\` keeps the next runs from choosing it."
for _ in 1 2 3 4 5; do
  ask -X POST "$run/cancel" >/dev/null && break
  sleep "$every"
done
exit 1
