#!/usr/bin/env bash
# plan.sh JOB... prints the jobs our Mac takes, with a space around each.
# PR_MAC lists the candidates on an ordinary pull request, where there is no hosted fallback.
# MAC_RUNNER: the repository variable that `mac-runner.sh up` sets and `down` deletes.
# GH_TOKEN: the run's own token with `actions: read`.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=rules.sh
source "$here/rules.sh"
# shellcheck source=github.sh
source "$here/github.sh"

skip() {
  echo "Our Mac skips $1 ($2)." | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}" >&2
}

none() {
  if [[ -n ${PR_MAC:-} ]]; then skip "$PR_MAC" "$1"; else echo "GitHub's Macs: $1" >&2; fi
  echo "jobs="
  exit 0
}

[[ -n ${MAC_RUNNER:-} ]] || none "ours is off"
why=$(trusted_run) || none "$why"
queue=$(mac_backlog) || none "GitHub does not say what ours has to do"
echo "Our Mac has $queue minutes of work from other runs." >&2

ours='' left='' cli=0
while read -r job minutes name; do
  [[ " ${PR_MAC:-$*} " == *" $job "* ]] || continue
  if [[ $job == "$MAC_HARMONY_JOB" ]] && ! has_harmony_tools; then
    echo "left out, our Mac has no HarmonyOS tools: $name" >&2
    continue
  fi
  # Charge the CLI to its first consumer. Clippy needs no artifact.
  if [[ -n ${PR_MAC:-} && $job == build-cli-macos ]]; then
    cli=$minutes
    continue
  fi
  cost=$minutes
  [[ $job == rust-clippy ]] || cost=$((cost + cli))
  if ((queue + cost <= MAC_QUEUE_MINUTES)); then
    if ((cost > minutes)); then
      ours=" build-cli-macos$ours"
      cli=0
    fi
    queue=$((queue + cost))
    ours+=" $job"
    echo "ours, done in about $queue minutes: $name" >&2
  else
    if [[ -n ${PR_MAC:-} || $job == "$MAC_HARMONY_JOB" ]]; then where="left out"; else where="GitHub's"; fi
    left+=" $job"
    echo "$where, ours would need $((queue + cost)) minutes: $name" >&2
  fi
done <<<"$MAC_JOBS"
((cli == 0)) || left=" build-cli-macos$left"
if [[ -n ${PR_MAC:-} && -n $left ]]; then skip "${left# }" "queue exceeds $MAC_QUEUE_MINUTES minutes"; fi
echo "jobs=${ours:+$ours }"
