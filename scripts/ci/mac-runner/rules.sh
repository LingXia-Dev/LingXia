# shellcheck shell=bash
# Sourced by the plan and the watch in CI and by the hook on the Mac: the same rule on both sides.
# The hook's copy is installed by `mac-runner.sh up`, so a pull request that edits this file changes
# nothing.

# shellcheck disable=SC2034
MAC_RUNNER_LABEL=lingxia-mac

# The jobs it may take, the most urgent first: job, minutes it needs there, name on GitHub. None that
# opens a window or serves on a port, none that names a secret (GitHub sends a job every secret it
# names, used or not), none whose result depends on GitHub's version of macOS.
# shellcheck disable=SC2034
MAC_JOBS='build-cli-macos 11 Build CLI (macos)
view-unit-tests 8 View unit tests
rust-clippy 7 Clippy
macos 10 example-macos
sdk-apple 7 Apple SDK Source Package
ios 11 example-ios
view-corpus 5 View corpus'

# A job goes to GitHub's machines when ours would be done with it later than in this many minutes.
# GitHub finds no machine for one request in three, and such a job waits for the end of the run
# (about 50 minutes) before it is asked for again.
# shellcheck disable=SC2034
MAC_QUEUE_MINUTES=60

mac_takes() {
  local job
  while read -r job _; do
    [[ $job != "$1" ]] || return 0
  done <<<"$MAC_JOBS"
  return 1
}

# Whether the run described by GITHUB_* may use our Mac. Prints why not.
# `main` stays on GitHub's: any job of its runs can write the caches that the signed Runner is built
# with, and it proves the pinned Xcode. So does a release branch. A merge queue's payload does not say
# whether its change came from a fork.
trusted_run() {
  case ${GITHUB_ACTOR:-} in
    '') echo "no actor"; return 1 ;;
    *'[bot]') echo "started by a bot, ${GITHUB_ACTOR}"; return 1 ;;
  esac
  case ${GITHUB_EVENT_NAME:-} in
    workflow_dispatch)
      case ${GITHUB_REF:-} in
        '' | refs/heads/main | refs/heads/release/* | refs/tags/*) echo "a run of ${GITHUB_REF:-nothing}"; return 1 ;;
      esac
      ;;
    pull_request)
      [[ ${GITHUB_HEAD_REF:-} != release/* ]] || { echo "a release"; return 1; }
      jq -e --arg repo "${GITHUB_REPOSITORY:?}" \
        '.pull_request | .head.repo.full_name == $repo and .user.type == "User"' \
        "${GITHUB_EVENT_PATH:?}" >/dev/null 2>&1 ||
        { echo "a pull request from a fork or by a bot"; return 1; }
      ;;
    *) echo "event ${GITHUB_EVENT_NAME:-unknown}"; return 1 ;;
  esac
}
