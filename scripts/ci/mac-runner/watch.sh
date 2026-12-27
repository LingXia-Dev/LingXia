#!/usr/bin/env bash
# Ends a run whose job waits for our Mac in vain. GitHub keeps such a job queued for 24 hours,
# `timeout-minutes` does not count the wait, and a queued job cannot be moved to another label.
# A second attempt of the run never chooses our Mac.
# JOB_NAME: the job's name as GitHub shows it.
# GH_TOKEN: the run's own token with `actions: write`.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=rules.sh
source "$here/rules.sh"
# shellcheck source=github.sh
source "$here/github.sh"

# Each look asks once for every run that is not done, and a run's token has 1000 questions an hour.
every=${WATCH_EVERY:-45}
gone_limit=${WATCH_GONE_SECONDS:-180}
wait_limit=${WATCH_WAIT_SECONDS:-1500}
run=$api/runs/${GITHUB_RUN_ID:?}

# By the clock: a slow GitHub must not stretch the limits beyond this job's own.
began=$SECONDS
seen=$SECONDS
while :; do
  # An answer that does not come counts as "still waiting": the limits below decide.
  state=$(ask "$run/jobs?per_page=100" | jq -r --arg job "$JOB_NAME" \
    '[.jobs[] | select(.name == $job)][0].status // empty' 2>/dev/null)
  case $state in
    in_progress | completed) echo "$JOB_NAME is on our Mac ($state)."; exit 0 ;;
  esac
  # A Mac that works on another job is there; one that has none and does not take this is not.
  busy=$(mac_jobs | grep ' in_progress ')
  [[ -z $busy ]] || seen=$SECONDS
  echo "waited $((SECONDS - began))s: $JOB_NAME ${state:-unknown}, our Mac works on: ${busy:-nothing}"
  ((SECONDS - seen >= gone_limit || SECONDS - began >= wait_limit)) && break
  sleep "$every"
done

echo "::error::Our Mac did not take $JOB_NAME. This run is cancelled; on GitHub's machines it goes on with: gh run rerun $GITHUB_RUN_ID --failed -R $GITHUB_REPOSITORY. If the Mac is off or busy with other builds, \`scripts/ci/mac-runner.sh down HOST\` keeps the next runs from choosing it."
for _ in 1 2 3 4 5; do
  ask -X POST "$run/cancel" >/dev/null && break
  sleep "$every"
done
exit 1
