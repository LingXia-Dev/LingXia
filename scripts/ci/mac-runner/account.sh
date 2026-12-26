# shellcheck shell=bash
# Sourced on the Mac: the account the runner has to itself.

# Somebody's own account: nothing of it is ended or deleted, whatever was typed.
administers() { [[ " $(id -Gn) " == *" admin "* ]]; }

# Whether the firewall rule of this user is off: it must not even reach this Mac's own ssh.
unwalled() { nc -z -G 2 127.0.0.1 22 >/dev/null 2>&1; }

# A job can leave a process running that the runner does not find: it looks by an environment
# variable, which a job can unset. This user has no other work, so whatever else of his runs is a
# leftover.
#
# leftovers ME UID, `pid ppid uid` lines on stdin: the processes of UID that neither ME descends from
# nor started, nor belong to an ssh session, which descends from root's sshd.
leftovers() {
  awk -v me="$1" -v uid="$2" '
    { parent[$1] = $2; owner[$1] = $3 }
    END {
      for (p = me; p > 1; p = parent[p]) keep[p] = 1
      for (p in owner) if (owner[p] == uid && !(p in keep)) {
        for (a = parent[p]; a > 1 && a != me && owner[a] == uid; a = parent[a]);
        if (a <= 1) print p
      }
    }'
}

# More than once: one that is starting others gets ahead of a single look.
end_leftovers() {
  local left
  administers && return
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    left=$(ps -axo pid=,ppid=,uid= | leftovers $$ "$(id -u)")
    [[ -n $left ]] || return 0
    # shellcheck disable=SC2086
    kill -KILL $left 2>/dev/null || true
    sleep 0.2
  done
}
