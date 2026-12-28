#!/bin/bash
# The runner's start hook, on the Mac, before the first step of any job. A pull request can write
# our label into its own copy of the workflow; this copy it cannot reach.
set -uo pipefail
# A failed hook only marks the job as failed: steps with `if: always()` and the `pre:` script of an
# action still run. Ending the Worker, our parent, ends the job, also when this script breaks by
# itself. The pause lets it send what was said.
trap 'sleep "${SAY_SECONDS:-2}"; kill -KILL "$PPID"' EXIT

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# jq and curl read settings from the home, which jobs can write.
export HOME=/var/empty
# shellcheck source=rules.sh
source "$here/rules.sh"
# shellcheck source=/dev/null
source "$here/settings"

refuse() {
  echo "::error::This Mac does not take the job: $1. \"Re-run failed jobs\" runs it on GitHub's machines."
  exit 1
}

[[ ${GITHUB_REPOSITORY:-} == "$REPOSITORY" ]] || refuse "it belongs to another repository"
release=''
if is_release; then
  release=1
  [[ ${GITHUB_JOB:-} == "$MAC_RELEASE_JOB" ]] || refuse "${GITHUB_JOB:-no job} does not run here"
  why=$(trusted_release) || refuse "$why"
else
  [[ ${GITHUB_WORKFLOW_REF:-} == "$REPOSITORY/.github/workflows/ci.yml@"* ]] || refuse "only CI and the SDK release run here"
  mac_takes "${GITHUB_JOB:-}" || refuse "${GITHUB_JOB:-no job} does not run here"
  why=$(trusted_run) || refuse "$why"
fi

# empty FOLDER [CONDITION...]: nothing of it that fits stays, or the job does not run. A job can lock
# a file.
empty() {
  [[ -d $1 ]] || return 0
  # shellcheck disable=SC2016
  find "$1" -mindepth 1 -maxdepth 1 "${@:2}" -exec /bin/sh -c \
    'chflags -R nouchg "$1"; chmod -RN "$1"; chmod -R u+rwX "$1"; rm -rf "$1"' _ {} \; 2>/dev/null
  [[ -z $(find "$1" -mindepth 1 -maxdepth 1 "${@:2}") ]] || refuse "$1 keeps what other jobs left"
}
# A release meets nothing a pull request left: not its checkout or what lies above it, where cargo and
# npm look for settings, not its Node.js, its temporary files or what xcrun remembers. `_actions` and
# `_temp` the runner has made anew for this job. The job itself takes a new home and target below TMPDIR.
fresh() {
  local above
  above=$(dirname "${GITHUB_WORKSPACE:?}")
  empty "$GITHUB_WORKSPACE"
  empty "$above" ! -path "$GITHUB_WORKSPACE"
  empty "$(dirname "$above")" ! -path "$above" ! -name _actions ! -name _temp ! -name _PipelineMapping
  empty "${TMPDIR:?}" ! -name 'dotnet-*' ! -name 'clr-*'
  empty "$(getconf DARWIN_USER_TEMP_DIR 2>/dev/null)" -name 'xcrun_db*'
}

# The supervisor writes this file once it holds the build lock.
for ((waited = 0; waited < ${GO_SECONDS:-600}; waited++)); do
  if [[ -e $here/../state/go ]]; then
    [[ -z $release ]] || fresh
    trap - EXIT
    exit 0
  fi
  ((waited % 60)) || echo "Waiting for the build that uses this Mac..."
  sleep 1
done
refuse "another build has used it for ten minutes"
