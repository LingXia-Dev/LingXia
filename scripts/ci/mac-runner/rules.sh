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
view-corpus 5 View corpus
harmony-har 4 Harmony SDK HAR'

# This one has no other machine: GitHub's lack the tools, and without ours it is skipped.
# shellcheck disable=SC2034
MAC_HARMONY_JOB=harmony-har

# Where `setup --harmony` puts the HarmonyOS command line tools: root's, so that no job changes what a
# release is built with.
# shellcheck disable=SC2034
HARMONY_TOOLS=/Library/LingXiaCIRunner/command-line-tools

# What `up` writes behind the Mac's name in the repository variable when the tools are there.
has_harmony_tools() { [[ ${MAC_RUNNER:-} == *' harmony' ]]; }

# The one job of a release that runs there, in sdk-release.yml, and its name on GitHub.
# shellcheck disable=SC2034
MAC_RELEASE_JOB=harmony MAC_RELEASE_NAME='SDK / HarmonyOS'

# A job goes to GitHub's machines when ours would be done with it later than in this many minutes.
# GitHub finds no machine for one request in three, and such a job waits for the end of the run
# (about 50 minutes) before it is asked for again.
# shellcheck disable=SC2034
MAC_QUEUE_MINUTES=65

mac_takes() {
  local job
  while read -r job _; do
    [[ $job != "$1" ]] || return 0
  done <<<"$MAC_JOBS"
  return 1
}

# Whether the run described by GITHUB_* may use our Mac. Prints why not.
# Only GitHub's machines save caches. A dispatch of main tests the pinned Xcode.
# A merge queue's payload does not say whether its change came from a fork.
trusted_run() {
  case ${GITHUB_ACTOR:-} in
    '') echo "no actor"; return 1 ;;
    *'[bot]') echo "started by a bot, ${GITHUB_ACTOR}"; return 1 ;;
  esac
  case ${GITHUB_EVENT_NAME:-} in
    push)
      [[ ${GITHUB_REPOSITORY:-} == LingXia-Dev/LingXia && ${GITHUB_REF:-} == refs/heads/main ]] ||
        { echo "not a push to our main"; return 1; }
      ;;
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

# Whether this run is the SDK release's, by the workflow of the branch or tag it is for.
is_release() { [[ ${GITHUB_WORKFLOW_REF:-} == "$GITHUB_REPOSITORY/.github/workflows/sdk-release.yml@${GITHUB_REF:-}" ]]; }

# Whether the release described by GITHUB_* may be built there: from a tag whose commit is on `main`
# or a release branch, by the workflow of such a branch or of that tag. Prints why not.
trusted_release() {
  local tag='' branches branch
  is_release || { echo "not the SDK release"; return 1; }
  case ${GITHUB_EVENT_NAME:-}:${GITHUB_REF:-} in
    workflow_dispatch:refs/heads/main | workflow_dispatch:refs/heads/release/*)
      tag=$(jq -r '.inputs.tag // empty' "${GITHUB_EVENT_PATH:?}" 2>/dev/null) ;;
    push:refs/tags/*) tag=${GITHUB_REF#refs/tags/} ;;
    *) echo "a run of ${GITHUB_REF:-nothing}"; return 1 ;;
  esac
  [[ $tag =~ ^lingxia-sdk-v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "no release tag: $tag"; return 1; }
  branches=$(set -o pipefail; github_says 'git/matching-refs/heads/release/?per_page=100' | jq -r '.[].ref') ||
    { echo "GitHub does not name the release branches"; return 1; }
  for branch in refs/heads/main $branches; do
    # The branch has all the tag has.
    case $(github_says "compare/$branch...refs/tags/$tag?per_page=1" | jq -r .status 2>/dev/null) in
      behind | identical) return 0 ;;
    esac
  done
  echo "$tag is not on main or a release branch"
  return 1
}

# The repository is public: the hook on the Mac asks without a token. `-q`: no settings of a job's.
github_says() {
  curl -q -sSf --retry 3 --max-time 30 ${GH_TOKEN:+-H "Authorization: Bearer $GH_TOKEN"} \
    "${GITHUB_API_URL:-https://api.github.com}/repos/$GITHUB_REPOSITORY/$1"
}
