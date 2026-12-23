#!/usr/bin/env bash
set -euo pipefail

SCRIPT="$(dirname "$0")/ci-tier.sh"
expect() {
  local want="$1"; shift
  local got
  got=$(env "$@" bash "$SCRIPT")
  [[ "$got" == "full=$want" ]] || { echo "expected full=$want, got $got for $*" >&2; exit 1; }
}

expect false EVENT_NAME=pull_request
expect true EVENT_NAME=pull_request FULL_LABEL=true
expect true EVENT_NAME=pull_request IS_RELEASE=true
expect true EVENT_NAME=merge_group
expect true EVENT_NAME=push
expect true EVENT_NAME=workflow_dispatch
echo "ci tier ok"
