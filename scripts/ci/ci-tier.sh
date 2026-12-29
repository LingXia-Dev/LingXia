#!/usr/bin/env bash
# Full runs can use hosted Macs, Windows and the phone SDK builds.
# pr_mac lists the checks an ordinary pull request can run on our own Mac.
set -euo pipefail

if [[ ${EVENT_NAME:?} != pull_request || ${IS_RELEASE:-false} == true || ${FULL_LABEL:-false} == true ]]; then
  echo full=true
  exit 0
fi

# Only direct Apple changes need the example and SDK builds on each push.
jobs=''
[[ ${RUST:-} == true ]] && jobs+=' view-unit-tests rust-clippy'
[[ ${APPLE:-} == true || ${EX_MACOS:-} == true ]] && jobs+=' macos'
[[ ${APPLE:-} == true || ${SDK_RELEASE:-} == true ]] && jobs+=' sdk-apple'
[[ ${APPLE:-} == true || ${EX_IOS:-} == true ]] && jobs+=' ios'
[[ ${RUST:-} == true || ${NPM:-} == true ]] && jobs+=' view-corpus'
echo full=false
echo "pr_mac=${jobs:+build-cli-macos$jobs}"
