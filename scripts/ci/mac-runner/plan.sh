#!/usr/bin/env bash
# plan.sh JOB... prints `jobs= JOB JOB ... `, those of the run's jobs that our Mac takes, with a space
# around each; `jobs=` when it takes none. Never fails: whatever goes wrong here means GitHub's
# machines.
# MAC_RUNNER: the repository variable that `mac-runner.sh up` sets and `down` deletes.
# GH_TOKEN: the run's own token with `actions: read`.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=rules.sh
source "$here/rules.sh"
# shellcheck source=github.sh
source "$here/github.sh"

github() {
  echo "GitHub's Macs: $1" >&2
  echo "jobs="
  exit 0
}

[[ -n ${MAC_RUNNER:-} ]] || github "ours is off"
why=$(trusted_run) || github "$why"
queue=$(mac_backlog) || github "GitHub does not say what ours has to do"
echo "Our Mac has $queue minutes of work from other runs." >&2

ours=''
while read -r job minutes name; do
  [[ " $* " == *" $job "* ]] || continue
  if [[ $job == "$MAC_HARMONY_JOB" ]] && ! has_harmony_tools; then
    echo "left out, our Mac has no HarmonyOS tools: $name" >&2
    continue
  fi
  if ((queue + minutes <= MAC_QUEUE_MINUTES)); then
    queue=$((queue + minutes))
    ours+=" $job"
    echo "ours, done in about $queue minutes: $name" >&2
  else
    [[ $job == "$MAC_HARMONY_JOB" ]] && where="left out" || where="GitHub's"
    echo "$where, ours would need $((queue + minutes)) minutes: $name" >&2
  fi
done <<<"$MAC_JOBS"
echo "jobs=${ours:+$ours }"
