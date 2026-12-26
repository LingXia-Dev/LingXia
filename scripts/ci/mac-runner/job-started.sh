#!/bin/bash
# The runner's start hook, on the Mac, before the first step of any job. A pull request can write
# our label into its own copy of the workflow; this copy it cannot reach.
set -uo pipefail
# A failed hook only marks the job as failed: steps with `if: always()` and the `pre:` script of an
# action still run. Ending the Worker, our parent, ends the job, also when this script breaks by
# itself. The pause lets it send what was said.
trap 'sleep 2; kill -KILL "$PPID"' EXIT

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=rules.sh
source "$here/rules.sh"
# shellcheck source=/dev/null
source "$here/settings"

refuse() {
  echo "::error::This Mac does not take the job: $1. \"Re-run failed jobs\" runs it on GitHub's machines."
  exit 1
}

[[ ${GITHUB_REPOSITORY:-} == "$REPOSITORY" ]] || refuse "it belongs to another repository"
[[ ${GITHUB_WORKFLOW_REF:-} == "$REPOSITORY/.github/workflows/ci.yml@"* ]] || refuse "only the CI workflow runs here"
mac_takes "${GITHUB_JOB:-}" || refuse "${GITHUB_JOB:-no job} does not run here"
why=$(trusted_run) || refuse "$why"

# The supervisor writes this file once it holds the build lock.
for ((waited = 0; waited < ${GO_SECONDS:-600}; waited++)); do
  [[ -e $here/../state/go ]] && { trap - EXIT; exit 0; }
  ((waited % 60)) || echo "Waiting for the build that uses this Mac..."
  sleep 1
done
refuse "another build has used it for ten minutes"
