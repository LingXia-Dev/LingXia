#!/usr/bin/env bash
# Prints `mac=true` when the HarmonyOS job of an SDK release goes to our Mac, else `mac=false` and a warning:
# no other machine has the tools, and the release goes on without it. Never fails.
# MAC_RUNNER: the repository variable that `mac-runner.sh up` sets.
# GH_TOKEN: the run's own token with `contents: read`.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=rules.sh
source "$here/rules.sh"

left_out() {
  echo "::warning::Released without the HarmonyOS SDK: $1." >&2
  echo "Released without the HarmonyOS SDK: $1." >>"${GITHUB_STEP_SUMMARY:-/dev/null}"
  echo "mac=false"
  exit 0
}

[[ -n ${MAC_RUNNER:-} ]] || left_out "our Mac is off (\`scripts/ci/mac-runner.sh up HOST\`)"
has_harmony_tools || left_out "our Mac has no HarmonyOS tools (\`setup\` with \`--harmony\`)"
why=$(trusted_release) || left_out "$why"
echo "mac=true"
