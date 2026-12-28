#!/bin/bash
# Runs on the Mac for as long as it is up, outside the sandbox. It has the runner online only while
# nobody holds the build lock and the disk has room, and holds that lock itself during a job.
set -uo pipefail
set -m

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
# shellcheck source=/dev/null
source "$root/etc/settings"
# shellcheck source=account.sh
source "$root/etc/account.sh"
# shellcheck source=rules.sh
source "$root/etc/rules.sh"
state=$root/state
temp=$(cd "$(getconf DARWIN_USER_TEMP_DIR)/.." && pwd -P)
every=${SUPERVISOR_EVERY:-3}
# After a job the lock stays with CI this long: the next job of the same run starts within seconds,
# and a build that got in between would cost that run its other machines.
linger=${SUPERVISOR_LINGER:-60}
listener=''
holder=''
started=0
worked=''
rm -f "$state/go" "$state/hold" "$state/stop" "$state/stop-now"

say() {
  [[ $(cat "$state/status" 2>/dev/null) == "$1" ]] && return
  echo "$1" >"$state/status"
  echo "$(date '+%F %T') $1"
}

alive() { [[ -n $listener ]] && kill -0 "$listener" 2>/dev/null; }
# Without its listener it is no job but something that took the name.
working() { alive && pgrep -u "$(id -u)" -f "^$root/app/bin/Runner\.Worker " >/dev/null; }
free_gb() { df -g "$root" | awk 'NR == 2 { print $4 }'; }
lock_taken() { [[ -n $LOCK && -e $LOCK ]] && ! lockf -k -s -t 0 "$LOCK" true; }

# Whoever holds the lock lives as long as `hold` exists and this process does.
take_lock() {
  : >"$state/hold"
  if [[ -z $LOCK ]]; then : >"$state/go"; return; fi
  # shellcheck disable=SC2016
  lockf -k -s -t 0 "$LOCK" /bin/bash -c \
    ': >"$1/go"; while [[ -e $1/hold ]] && kill -0 "$2" 2>/dev/null; do sleep 1; done; rm -f "$1/go"' \
    _ "$state" $$ &
  holder=$!
}
release_lock() {
  rm -f "$state/hold" "$state/go"
  [[ -z $holder ]] || wait "$holder"
  holder=''
}

start_listener() {
  started=$SECONDS
  (
    cd "$root/app" || exit 1
    # The runner stops on SIGINT, which everything started in the background of a script ignores.
    # A clean environment: whatever the shell of `up` had, tokens included, stays out of the jobs.
    # shellcheck disable=SC2016
    exec /usr/bin/perl -e '$SIG{INT} = "DEFAULT"; exec @ARGV' env -i HOME="$HOME" USER="$USER" LOGNAME="$USER" SHELL=/bin/bash LANG=en_US.UTF-8 \
      PATH="$root/etc/bin:/usr/bin:/bin:/usr/sbin:/sbin" TMPDIR="$root/tmp" \
      LINGXIA_CI_TARGET="$root/target" CARGO_BUILD_JOBS="$JOBS" LINGXIA_HARMONY_TOOLS="$HARMONY_TOOLS" \
      ACTIONS_RUNNER_HOOK_JOB_STARTED="$root/etc/job-started.sh" \
      ACTIONS_RUNNER_HOOK_JOB_COMPLETED="$root/etc/job-completed.sh" \
      nice -n 10 sandbox-exec -D ROOT="$root" -D HOMES="$(dirname "$HOME")" \
      -D OWN_HOME="$HOME" -D OWN_TEMP="$temp" -f "$root/etc/sandbox.sb" \
      "$root/app/bin/Runner.Listener" run --once
  ) </dev/null >>"$state/runner.log" 2>&1 &
  listener=$!
}

# Also for one that is gone by itself, as it is after each job: what the job started may not be.
stop_listener() {
  [[ -n $listener ]] || return 0
  if alive; then
    started=0
    kill -INT "$listener"
    for ((i = 0; i < 60; i++)); do
      alive || break
      sleep 1
    done
    alive && kill -KILL "$listener"
  fi
  listener=''
  end_leftovers
}

trap 'stop_listener; release_lock; say "off"; exit 0' TERM INT HUP

while :; do
  if working && [[ ! -e $state/stop-now ]]; then
    [[ -e $state/go ]] || take_lock
    started=0
    [[ ! -e $state/go ]] || worked=$SECONDS
    say "working on a job"
  else
    if [[ -z $worked || ! -e $state/go ]] || ((SECONDS - worked >= linger)); then release_lock; fi
    if [[ -e $state/stop || -e $state/stop-now ]]; then
      stop_listener
      release_lock
      say "off"
      exit 0
    elif [[ -z $holder ]] && lock_taken; then
      stop_listener
      say "off for now: another build holds $LOCK"
    elif (($(free_gb) < FLOOR_GB)); then
      stop_listener
      release_lock
      [[ -z $(ls -A "$root/target") ]] || bash "$root/etc/prune.sh" "$root/target" "$FLOOR_GB" "$LIMIT_GB"
      say "off for now: less than $FLOOR_GB GB free"
    elif ! alive; then
      stop_listener
      # A runner GitHub turns away (deleted there, version too old) exits at once: do not hammer.
      if unwalled; then
        say "off for now: the firewall rule is gone; type setup again"
      elif ((started == 0 || SECONDS - started > 60)); then
        start_listener
        say "waiting for a job"
      else
        say "the runner stopped by itself, next try within a minute; see $state/runner.log"
      fi
    else
      say "waiting for a job"
    fi
  fi
  sleep "$every"
done
