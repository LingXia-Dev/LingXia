#!/bin/bash
# The runner's end hook. The checkout stays without its untracked files: cargo goes by a file's
# time, and a fresh clone would make every crate of ours new.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=/dev/null
source "$here/settings"

if [[ -d ${GITHUB_WORKSPACE:-}/.git ]]; then
  git -C "$GITHUB_WORKSPACE" clean -ffdxq || find "$GITHUB_WORKSPACE" -mindepth 1 -maxdepth 1 -exec rm -rf {} +
fi
# The runner's own sockets live there too.
[[ -z ${TMPDIR:-} ]] || find "$TMPDIR" -mindepth 1 -maxdepth 1 ! -name 'dotnet-*' ! -name 'clr-*' -exec rm -rf {} +
# A release had a target below TMPDIR.
[[ ! -d ${LINGXIA_CI_TARGET:-} ]] || bash "$here/prune.sh" "$LINGXIA_CI_TARGET" "$FLOOR_GB" "$LIMIT_GB"
exit 0
