#!/usr/bin/env bash
set -euo pipefail

SCRIPT="$(dirname "$0")/ci-tier.sh"
expect() {
  local want="$1" got
  shift
  got=$(env EVENT_NAME=pull_request FULL_LABEL=false IS_RELEASE=false RUST=false NPM=false APPLE=false \
    EX_MACOS=false EX_IOS=false SDK_RELEASE=false "$@" bash "$SCRIPT")
  [[ $got == "$want" ]] || { echo "expected $want, got $got for $*" >&2; exit 1; }
}

pr=$'full=false\npr_mac='
expect "$pr" # docs only
expect "$pr" CI_F=true AUTOMATION_CI=true
expect "${pr}build-cli-macos view-unit-tests rust-clippy view-corpus" RUST=true
expect "${pr}build-cli-macos macos sdk-apple ios" APPLE=true
expect "${pr}build-cli-macos macos" EX_MACOS=true
expect "${pr}build-cli-macos ios" EX_IOS=true
expect "${pr}build-cli-macos view-corpus" NPM=true
expect "${pr}build-cli-macos view-unit-tests rust-clippy macos sdk-apple ios view-corpus" RUST=true APPLE=true NPM=true
expect full=true FULL_LABEL=true RUST=true
expect full=true IS_RELEASE=true
expect full=true EVENT_NAME=merge_group
expect full=true EVENT_NAME=push
expect full=true EVENT_NAME=workflow_dispatch
echo "ci tier ok"
