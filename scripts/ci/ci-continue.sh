#!/usr/bin/env bash
# Repeats the jobs a CI run lost, and only those: it ends without a repeat when anything in the run is
# really red, when somebody cancelled it, when its commit is no longer the newest, or after its last
# repeat: the second, on main and release branches the eighth. Always says which. Reads the run only through the API.
# RUN_ID, GITHUB_REPOSITORY; GH_TOKEN with `actions: write`, `checks: read`, `pull-requests: read`.
# DRY_RUN=1 says what it would do.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=mac-runner/rules.sh
source "$here/mac-runner/rules.sh"
repo=repos/${GITHUB_REPOSITORY:?}
say() {
  echo "$1"
  [[ -z ${GITHUB_STEP_SUMMARY:-} ]] || echo "$1" >>"$GITHUB_STEP_SUMMARY"
}
no() {
  say "Not repeated: $1."
  exit 0
}

run=$(gh api "$repo/actions/runs/${RUN_ID:?}")
of() { jq -r "$1 // empty" <<<"$run"; }
attempt=$(of .run_attempt) sha=$(of .head_sha) branch=$(of .head_branch) event=$(of .event) conclusion=$(of .conclusion)
# A run of main or of a release has every macOS job, and nobody pushes to it again: in a bad hour
# GitHub refuses it a Mac four times and more.
case $branch in main | release/*) repeats=8 ;; *) repeats=2 ;; esac
say "Run $RUN_ID of $branch, attempt $attempt: ${conclusion:-not over}."
[[ $(of .status) == completed ]] || no "it is not over"
[[ $conclusion != success ]] || no "it is green"
((attempt <= repeats)) || no "it had its $repeats repeats"

# Only the newest commit: repeating an older run would also cancel the newer one.
newest_or_no() {
  local newest latest
  case $event in
    pull_request)
      newest=$(gh api --method GET "$repo/pulls" -f state=open -f "head=$(of .head_repository.owner.login):$branch" --jq '.[0].head.sha // empty')
      [[ -n $newest ]] || no "its pull request is closed"
      ;;
    push | workflow_dispatch) newest=$(gh api "$repo/git/ref/heads/$branch" --jq .object.sha) || no "its branch is gone" ;;
    *) no "a run for $event starts again by itself" ;;
  esac
  [[ $newest == "$sha" ]] || no "a newer commit is there"
  latest=$(gh api --method GET "$repo/actions/workflows/ci.yml/runs" -f "branch=$branch" -f "event=$event" -f per_page=1 --jq '.workflow_runs[0].id // empty')
  [[ $latest == "$RUN_ID" ]] || no "a newer run is there"
}
newest_or_no

# `stepped`: a step of it failed. GitHub fails such a step in every job that is red by itself, one
# that cannot be set up included.
jobs=$(gh api --paginate "$repo/actions/runs/$RUN_ID/jobs?per_page=100" --jq '.jobs[]
  | select(.conclusion | IN("success", "skipped", "neutral") | not)
  | [.id, .conclusion, any(.labels[]; . == "'"$MAC_RUNNER_LABEL"'"), any(.steps[]?; .conclusion == "failure"), .name] | @tsv')

notes() {
  local wait
  for wait in 5 15 0; do
    gh api "$repo/check-runs/$1/annotations" --jq '.[].message' && return
    sleep "$wait"
  done
  return 1
}
add() { printf -v "$1" '%s' "${!1:+${!1}, }$name"; }
red='' late='' gone='' died='' lost='' hand=''
while IFS=$'\t' read -r id ended ours stepped name; do
  case $name in '' | "CI Success") continue ;; esac
  said=$(notes "$id") || no "GitHub does not say why $name ended"
  case $name:$ended:$said in
    "Our Mac:"*) [[ $said != *"Our Mac did not take"* ]] || gone=1 ;;
    *:cancelled:*"was not acquired by Runner"* | *:abandoned:*"was not acquired by Runner"*) add lost ;;
    # `Test` gates nothing (it is not in CI Success), so it holds up nothing either.
    Test:*) ;;
    *"exceeded the maximum execution time"*) add late ;;
    *:cancelled:* | *:abandoned:*) [[ $said != *"The run was canceled by @"* ]] || hand=1 ;;
    *:failure:*)
      # Our Mac went away under it, or its hook refused it.
      if [[ $ours == true && ($stepped == false || $said == *"lost communication with the server"*) ]]; then add died; else add red; fi
      ;;
    *) add red ;;
  esac
done <<<"$jobs"
[[ -z $red ]] || no "really red: $red"
# GitHub calls these cancelled too.
[[ -z $late ]] || no "out of time: $late"
if [[ -n $gone ]]; then
  # The watch cancelled the run, whoever GitHub names for it.
  say "Our own Mac did not take its jobs."
else
  [[ -z $hand ]] || no "it was cancelled by hand"
  [[ $conclusion != cancelled ]] || no "it was cancelled by hand or by a newer run"
  [[ -n $lost$died ]] || no "no job was lost for want of a machine"
fi
[[ -z $died ]] || say "Our own Mac went away or refused: $died."
[[ -z $lost ]] || say "GitHub found no machine for: $lost."

[[ -z ${DRY_RUN:-} ]] || { say "It would be repeated now (repeat $attempt of $repeats)."; exit 0; }
# GitHub calls a run over a moment before it lets anybody repeat it.
for wait in 5 15 30 60 0; do
  # A push may have come since.
  newest_or_no
  if gh api -X POST "$repo/actions/runs/$RUN_ID/rerun-failed-jobs" >/dev/null; then
    say "Repeated (repeat $attempt of $repeats): what was not green runs again on GitHub's machines."
    exit 0
  fi
  sleep "$wait"
done
say "GitHub refuses the repeat. By hand: gh run rerun $RUN_ID --failed -R $GITHUB_REPOSITORY"
exit 1
