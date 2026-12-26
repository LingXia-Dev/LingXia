#!/usr/bin/env bash
# pick.sh JOB prints `mac_job=JOB` when our Mac may take that job now, else `mac_job=`. Never fails:
# whatever goes wrong here means GitHub's machines.
# MAC_RUNNER: the repository variable that `mac-runner.sh up` sets and `down` deletes.
# GH_TOKEN: the run's own token with `actions: read`.
set -uo pipefail

job=${1:?}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=rules.sh
source "$here/rules.sh"
# shellcheck source=github.sh
source "$here/github.sh"

github() {
  echo "GitHub's Macs: $1" >&2
  echo "mac_job="
  exit 0
}

[[ -n ${MAC_RUNNER:-} ]] || github "ours is off"
[[ ${GITHUB_RUN_ATTEMPT:-1} == 1 ]] || github "a second attempt"
mac_takes "$job" || github "$job does not run on ours"
why=$(trusted_run) || github "$why"
jobs=$(mac_jobs) || github "GitHub does not say whether ours is busy"
[[ -z $jobs ]] || github "ours is busy with $jobs"
echo "Our Mac: $job" >&2
echo "mac_job=$job"
