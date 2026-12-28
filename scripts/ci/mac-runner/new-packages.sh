#!/usr/bin/env bash
# new-packages.sh prints `new=false` when the pull request's lock files name no package or version
# that its base does not have: a crate that starts to use one already there adds no other line. Any
# doubt, and any change to a lock file of npm or Swift, is `new=true`.
# Runs on the merge commit GitHub made, with both its parents.
set -uo pipefail

new() {
  echo "New packages: $1" >&2
  echo "new=true"
  exit 0
}

git rev-parse -q --verify 'HEAD^2' >/dev/null || new "not a pull request's merge commit"
others=$(git diff --name-only HEAD^1 HEAD -- '*package-lock.json' '*Package.resolved') || new "no comparison"
[[ -z $others ]] || new "$others"
crates=$(git diff --text --no-ext-diff -U0 HEAD^1 HEAD -- '*Cargo.lock') || new "no comparison"
added=$(grep -E '^\+ *(name|version|source|checksum) *=' <<<"$crates")
[[ -z $added ]] || new "$added"
echo "new=false"
