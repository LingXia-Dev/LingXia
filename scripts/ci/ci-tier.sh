#!/usr/bin/env bash
# Prints `full=true|false`: whether this run needs the macOS and Windows machines and the
# phone SDK builds. A pull request gets the Linux checks on each push and the whole set once,
# in the merge queue; the `full-ci` label or a release branch asks for it earlier.
set -euo pipefail

full=true
if [[ "${EVENT_NAME:?}" == "pull_request" && "${IS_RELEASE:-false}" != "true" && "${FULL_LABEL:-false}" != "true" ]]; then
  full=false
fi
echo "full=$full"
