# shellcheck shell=bash
# Sourced by the choice in CI and by the hook on the Mac: the same rule on both sides. The hook's
# copy is installed by `mac-runner.sh up`, so a pull request that edits this file changes nothing.

# shellcheck disable=SC2034
MAC_RUNNER_LABEL=lingxia-mac

# The jobs it may take: none that opens a window, none that is given a secret.
mac_takes() {
  case $1 in
    build-cli-macos | sdk-apple | ios) ;;
    *) return 1 ;;
  esac
}

# Whether the run described by GITHUB_* may use our Mac. Prints why not.
# `main` stays on GitHub's: it saves the caches, signs the Runner and proves the pinned Xcode. So
# does a release branch. A merge queue's payload does not say whether its change came from a fork.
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
