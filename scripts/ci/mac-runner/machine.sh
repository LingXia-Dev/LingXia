#!/bin/bash
# The Mac's half of `mac-runner.sh`, installed next to the runner. It has no GitHub login: a
# registration token comes in on stdin, is used once and is never written down.
set -euo pipefail

# The newest release; GitHub stops accepting a version 63 days after a newer one. Take the
# checksum from the release notes of https://github.com/actions/runner/releases.
VERSION=2.339.1
SHA256=7858ee3f0b31047857e4d2a5ab1858ac57dc585152033cc3c806434376826962

# Made by admin.sh.
LOCK_NAME=/Users/Shared/lingxia-build.lock

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
state=$root/state
# shellcheck source=rules.sh
source "$root/etc/rules.sh"
# shellcheck source=account.sh
source "$root/etc/account.sh"

fail() {
  echo "error: $*" >&2
  exit 1
}

running() { [[ -e $state/supervisor.lock ]] && ! lockf -k -s -t 0 "$state/supervisor.lock" true; }

# prepare REPOSITORY FLOOR_GB LIMIT_GB
prepare() {
  running && fail "this Mac is already up"
  [[ $(uname -s)/$(uname -m) == Darwin/arm64 ]] || fail "only a Mac with Apple silicon, as GitHub's are"
  [[ $(id -u) != 0 ]] || fail "not as root"
  ! unwalled || fail "the firewall rule for $USER is off: type setup again"
  command -v jq >/dev/null || fail "jq is missing (macOS 15 and later have it)"
  xcrun --sdk iphoneos --show-sdk-path >/dev/null 2>&1 || fail "Xcode with the iOS SDK is missing"
  mkdir -p "$root"/{work,target,tmp,state}
  local jobs lock=''
  jobs=$(($(sysctl -n hw.memsize) / 2147483648))
  if [[ -e $LOCK_NAME || -L $LOCK_NAME ]]; then
    lock=$LOCK_NAME
    # The builds have the same file by another name, unless one of them replaced it.
    (($(stat -f %l "$lock") > 1)) || fail "the build lock is not the builds' own any more: they must use \`lockf -k\`. Type setup again"
    lockf -k -s -t 0 "$lock" true || fail "another build on this Mac holds the lock: type up when it is done"
  else
    echo "without a build lock: CI and other builds on this Mac do not take turns"
  fi
  local free
  free=$(df -g "$root" | awk 'NR == 2 { print $4 }')
  ((free >= $2)) || fail "$free GB are free, and it takes no job under $2 (--floor)"
  printf 'REPOSITORY=%q\nFLOOR_GB=%q\nLIMIT_GB=%q\nLOCK=%q\nJOBS=%q\n' \
    "$1" "$2" "$3" "$lock" "$((jobs > 0 ? jobs : 1))" >"$root/etc/settings"
  [[ $(cat "$root/app/.version" 2>/dev/null) == "$VERSION" ]] && return
  rm -rf "$root/app"
  mkdir -p "$root/app/_diag"
  # Not in a folder jobs can write: a leftover could exchange it after the check.
  local archive=$root/app/runner.tar.gz
  curl -sSfL -o "$archive" "https://github.com/actions/runner/releases/download/v$VERSION/actions-runner-osx-arm64-$VERSION.tar.gz"
  echo "$SHA256  $archive" | shasum -a 256 -c - >/dev/null || fail "the runner's checksum is wrong"
  tar xzf "$archive" -C "$root/app"
  rm -f "$archive"
  echo "$VERSION" >"$root/app/.version"
}

forget() { rm -f "$root"/app/.runner "$root"/app/.runner_migrated "$root"/app/.credentials*; }

# register NAME, the token on stdin
register() {
  local token
  # shellcheck source=/dev/null
  source "$root/etc/settings"
  IFS= read -r token || [[ -n $token ]] || fail "no token"
  forget
  cd "$root/app"
  # shellcheck disable=SC2153
  # Through the environment: arguments are readable for every user of the machine.
  ACTIONS_RUNNER_INPUT_TOKEN=$token ./bin/Runner.Listener configure --unattended --replace \
    --url "https://github.com/$REPOSITORY" --name "$1" --labels "$MAC_RUNNER_LABEL" --no-default-labels \
    --work "$root/work" --disableupdate >"$state/register.log" 2>&1 ||
    { tail -5 "$state/register.log" >&2; fail "GitHub did not accept the runner"; }
}

start() {
  running && fail "this Mac is already up"
  [[ -e $root/app/.runner ]] || fail "not registered"
  end_leftovers
  nohup lockf -k -s -t 0 "$state/supervisor.lock" caffeinate -is /bin/bash "$root/etc/supervisor.sh" \
    </dev/null >>"$state/supervisor.log" 2>&1 &
  sleep 2
  running || fail "it did not start; see $state/supervisor.log"
}

# Whether this runner has shown that it refuses, with the hook it has now. `proven yes` notes it, in
# a folder jobs cannot write and a new version of the runner empties.
proven() {
  local hook=("$root/etc/job-started.sh" "$root/etc/rules.sh")
  if [[ -n ${1:-} ]]; then cat "${hook[@]}" >"$root/app/.proven"; else cat "${hook[@]}" | cmp -s - "$root/app/.proven"; fi
}

# stop [now]: after the job in hand, or by cancelling it
stop() {
  if running; then
    : >"$state/stop${1:+-now}"
    while running; do
      echo "  $(cat "$state/status" 2>/dev/null)"
      sleep 5
    done
  fi
  # The listener too, if the supervisor was killed.
  end_leftovers
  forget
}

# Where a job may leave something for the next one: the runner's folder, all of the home but .ssh,
# which jobs cannot write, and the parts of Library that are not macOS's.
kept_by_jobs() {
  # What is not there, or gone in the meantime, is no reason to stop.
  find "$root" -maxdepth 0 "$@" || true
  find "${HOME:?}" -mindepth 1 -maxdepth 1 ! -name .ssh ! -name Library "$@" || true
  find "$HOME/Library" -mindepth 1 -maxdepth 1 \
    \( -name Caches -o -name Developer -o -name org.swift.swiftpm -o -name LaunchAgents \) "$@" || true
} 2>/dev/null

# Deletes that, and says what it could not.
purge() {
  running && fail "this Mac is still up"
  administers && fail "$USER is somebody's account; nothing is deleted"
  # Ours alone since `up` accepted this user.
  [[ -e $root/etc/settings ]] || fail "nothing was set up here"
  # A job can lock a file, and macOS locks its own folders (Desktop, ...) by an ACL.
  # shellcheck disable=SC2016
  kept_by_jobs -exec /bin/sh -c \
    'chflags -R nouchg "$1"; chmod -RN "$1"; chmod -R u+rwX "$1"; rm -rf "$1"' _ {} \;
  local left='' path
  while IFS= read -r path; do
    case $path in
      # Closed by macOS to whatever comes over ssh, the jobs too.
      "$HOME"/Desktop | "$HOME"/Documents | "$HOME"/Downloads) ls "$path" >/dev/null 2>&1 || continue ;;
    esac
    left+=" $(printf %q "$path")" # a job chose the name
  done < <(kept_by_jobs)
  [[ -z $left ]] || fail "could not be deleted:$left. \`unsetup\` deletes the user $USER with it"
}

# Whether this user can use the HarmonyOS tools.
harmony() { [[ -x $HARMONY_TOOLS/bin/ohpm && -x $HARMONY_TOOLS/bin/hvigorw && -r $HARMONY_TOOLS/sdk/default/sdk-pkg.json ]]; }

status() {
  if running; then cat "$state/status"; else echo "off"; fi
  echo "free: $(df -g "$root" | awk 'NR == 2 { print $4 }') GB, ours: $(du -sg "$root" 2>/dev/null | cut -f1) GB"
}

command=${1:?}
shift
case $command in
  prepare | register | start | stop | proven | purge | harmony | status | running) "$command" "$@" ;;
  *) fail "unknown: $command" ;;
esac
