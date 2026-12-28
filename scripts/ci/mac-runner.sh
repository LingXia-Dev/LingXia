#!/usr/bin/env bash
# Lends one of our own Macs to the CI jobs named in mac-runner/rules.sh.
#
#   scripts/ci/mac-runner.sh setup ADMIN@HOST [--lock PATH] [--harmony PATH] [--print]   once
#   scripts/ci/mac-runner.sh up HOST [--floor GB] [--limit GB]          CI may use it
#   scripts/ci/mac-runner.sh down HOST [--now] [--purge]                CI may not
#   scripts/ci/mac-runner.sh status HOST
#   scripts/ci/mac-runner.sh unsetup ADMIN@HOST [--print]               takes setup back
#
# HOST is a name ssh knows; it is public in the log of each job. `gh` is needed here, where this is
# typed, with an account that administers the repository; that login never reaches the other Mac.
#   --lock   a file on that Mac that our own builds hold with `lockf -k`: no job while they do, and
#            the reverse. A path without / in front starts in ADMIN's home
#   --harmony  the folder of the HarmonyOS command line tools on that Mac, given like --lock: CI gets a
#            copy, and without one it leaves its HarmonyOS builds out. Again after an update of them
#   --print  do nothing; show every command setup or unsetup would give as administrator
#   --floor  free gigabytes below which no job is taken (12)
#   --limit  gigabytes of build output kept between jobs (20)
#   --now    cancel the job in hand instead of waiting for it
#   --purge  delete all that jobs left on the Mac
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repository=${LINGXIA_CI_REPOSITORY:-LingXia-Dev/LingXia}
# Outside the home folders, which the jobs' sandbox closes.
root=/Users/Shared/lingxia-ci-runner
# The repository variable CI reads: the name of the Mac that is up.
variable=MAC_RUNNER

fail() {
  echo "error: $*" >&2
  exit 1
}
usage() {
  sed -n '2,22s/^# \{0,1\}//p' "${BASH_SOURCE[0]}"
  exit "${1:-2}"
}
agrees() {
  local answer=''
  read -r -p "$1 [y/N] " answer || true
  [[ $answer == [yY] || $answer == yes ]]
}

command=${1:-}
[[ -n $command ]] || usage
shift
host='' lock='' harmony='' floor=12 limit=20 now='' purge='' print=''
while (($#)); do
  case $1 in
    --lock) lock=${2:?--lock needs a file}; shift ;;
    --harmony) harmony=${2:?--harmony needs a folder}; shift ;;
    --floor) floor=${2:?--floor needs a number}; shift ;;
    --limit) limit=${2:?--limit needs a number}; shift ;;
    --now) now=now ;;
    --purge) purge=1 ;;
    --print) print=print ;;
    -h | --help) usage 0 ;;
    -*) usage ;;
    *) [[ -z $host ]] || usage; host=$1 ;;
  esac
  shift
done
[[ $floor =~ ^[0-9]+$ && $limit =~ ^[0-9]+$ ]] || fail "--floor and --limit need whole gigabytes"

admin=''
case $command in
  setup | unsetup) [[ $host == ?*@?* ]] || usage; admin=${host%@*} host=${host##*@} ;;
  up | down | status) [[ -n $host && $host != *@* ]] || usage ;;
  -h | --help) usage 0 ;;
  *) usage ;;
esac
name=${host//[^A-Za-z0-9._-]/-}

# Runs a command on the Mac as the runner's user, with this script's stdin.
there() {
  local line
  printf -v line '%q ' "$@"
  ssh -o ConnectTimeout=10 -o BatchMode=yes "ci@$host" "$line"
}
machine() { there /bin/bash "$root/etc/machine.sh" "$@"; }
installed() { there test -e "$root/etc/machine.sh"; }

# A pull request's checkout would bring that pull request's hook, sandbox and administrator's script.
from_main() {
  git -C "$here" fetch -q origin main && git -C "$here" diff --quiet FETCH_HEAD -- mac-runner mac-runner.sh &&
    [[ -z $(git -C "$here" status --porcelain -- mac-runner mac-runner.sh) ]] ||
    fail "these scripts are not main's: type this in an up-to-date checkout of main"
}

# --- setup, unsetup ---

# The public half of the key ssh uses for the Mac.
public_key() {
  local file
  while read -r file; do
    file=${file/#\~/$HOME}.pub
    if [[ -r $file ]]; then cut -d' ' -f1,2 "$file" | head -1; return; fi
  done < <(ssh -G "ci@$host" 2>/dev/null | sed -n 's/^identityfile //p')
  fail "no ssh key here: ssh-keygen -t ed25519"
}
# The script goes over as text: nothing of it stays there, and only sudo sees the password.
as_admin() { # ACTION KEY
  local line
  if [[ -n $print ]]; then
    /bin/bash "$here/mac-runner/admin.sh" "$1" "$admin" "$2" "$lock" "$harmony" print
    return
  fi
  printf -v line '%q ' sudo /bin/bash -c "$(cat "$here/mac-runner/admin.sh")" lingxia-ci "$1" "$admin" "$2" "$lock" "$harmony"
  ssh -t -o ConnectTimeout=10 "$admin@$host" "$line"
}

setup() {
  local key
  [[ -n $print ]] || from_main
  key=$(public_key)
  if [[ -z $print ]]; then
    cat <<END
On $name, as administrator, this
  1. makes a user \`ci\` for the runner alone: no administrator, not shown at login
  2. keeps that user from the Mac's own services and the home network, by a firewall rule
  3. closes the home of $admin to other users of the Mac
  4. gives the build lock a second name outside that home${lock:+ ($lock)}
  5. lets this machine's ssh key in as \`ci\`${harmony:+
  6. copies the HarmonyOS tools ($harmony) to where \`ci\` can read them}
\`unsetup\` takes it back; \`--print\` shows every command. The password is asked for by $name itself.
END
    agrees "Go on?" || fail "nothing was done"
  fi
  as_admin setup "$key"
  [[ -z $print ]] || return 0
  there true || fail "$name does not let this machine in as ci"
  echo
  echo "$name is ready. From now on: scripts/ci/mac-runner.sh up $host"
}

unsetup() {
  if [[ -z $print ]]; then
    from_main
    local up rows
    if ! up=$(mac_up) || ! rows=$(runners); then fail "GitHub could not be asked whether $name is up"; fi
    [[ $up != "$name" && -z $rows ]] || fail "$name is up: \`down\` first"
    agrees "Delete the user ci on $name with all that jobs left, and take back the rest of setup?" || fail "nothing was done"
  fi
  as_admin unsetup -
}

# --- up, down, status ---

# The name alone. Cleaned like $name: others may set it, and it is printed.
mac_up() {
  gh variable list -R "$repository" --json name,value \
    --jq ".[] | select(.name == \"$variable\") | .value | split(\" \")[0] | gsub(\"[^A-Za-z0-9._-]\"; \"-\")"
}
runners() {
  gh api "repos/$repository/actions/runners?per_page=100" \
    --jq ".runners[] | select(.name == \"$name\") | \"\(.id) \(.status) \(if .busy then \"busy\" else \"idle\" end)\""
}

approval() {
  local rule=actions/permissions/fork-pr-contributor-approval policy
  policy=$(gh api "repos/$repository/$rule" --jq .approval_policy) ||
    fail "gh's account cannot read the settings of $repository"
  [[ $policy != all_external_contributors ]] || return 0
  echo "On GitHub, a stranger's pull request can run without anybody's approval ($policy)."
  agrees "Require approval for all outside contributors now?" || fail "not without that"
  gh api -X PUT "repos/$repository/$rule" -f approval_policy=all_external_contributors >/dev/null
}

proof=''
# Gives the Mac, before CI knows it, a job it must refuse, from a workflow of its own on a branch of
# its own: GitHub's runner goes on with some steps after a refusal, and only a real job shows whether
# ours does.
prove() {
  local seen='' run sha branch=mac-runner-proof-$RANDOM$RANDOM
  echo "Once for each version of the runner and its rules: does $name refuse a job that is not for it?"
  echo "This pushes a branch with one small workflow and deletes it again. It takes a few minutes."
  sha=$(gh api "repos/$repository/git/ref/heads/main" --jq .object.sha)
  gh api -X POST "repos/$repository/git/refs" -f "ref=refs/heads/$branch" -f "sha=$sha" >/dev/null
  proof=$branch
  gh api -X PUT "repos/$repository/contents/.github/workflows/mac-runner-proof.yml" -f "branch=$proof" \
    -f "message=ci: a job our Mac must refuse" \
    -f "content=$(sed "s/PROOF/$proof/" "$here/mac-runner/proof.yml" | base64 | tr -d '\n')" >/dev/null || fail "gh may not push a workflow: gh auth refresh -s workflow"
  for ((i = 0; i < 90; i++)); do
    run=$(gh api "repos/$repository/actions/runs?branch=$proof" --jq '.workflow_runs[0].id // empty')
    [[ -z $run ]] || seen=$(gh api "repos/$repository/actions/runs/$run/jobs" --jq \
      '.jobs[0] | "\(.status) \(.conclusion) \(.runner_name) \([.steps[]? | select(.name == "must not run") | .conclusion] | any(. == "success" or . == "failure"))"')
    [[ $seen != completed* ]] || break
    sleep "${PROVE_EVERY:-10}"
  done
  # GitHub's word, and the Mac's.
  [[ $seen == "completed failure $name false" || $seen == "completed cancelled $name false" ]] ||
    fail "$name did not refuse it as it should (${seen:-no answer})"
  there test ! -e "$root/target/$proof" || fail "$name ran a step of a job it refused"
  machine proven yes
  forget_proof
  echo "It refuses."
}
forget_proof() {
  [[ -n $proof ]] || return 0
  gh api -X DELETE "repos/$repository/git/refs/heads/$proof" >/dev/null || echo "delete the branch $proof on GitHub" >&2
  proof=''
}
# Whatever ends `up` before its end leaves nothing registered.
take_off() {
  trap - EXIT
  forget_proof
  machine stop now || true
  down_registration || echo "$again" >&2
  echo "$name is not up" >&2
}

up() {
  command -v gh >/dev/null || fail "gh is missing here"
  from_main
  local other groups row=''
  other=$(mac_up) || fail "GitHub could not be asked which Mac is up"
  [[ -z $other || $other == "$name" ]] || fail "$other is up: \`down $other\` first"
  approval
  groups=$(there id -Gn) || fail "$name does not let this machine in as ci: setup ADMIN@$host"
  [[ " $groups " != *" admin "* ]] || fail "ci administers $name"
  if installed && machine running; then fail "$name is already up"; fi

  # shellcheck disable=SC2016
  there /bin/bash -c 'set -e; mkdir -p "$1"; [[ -O $1 && ! -L $1 ]] || exit 1; chmod 700 "$1"; rm -rf "$1/etc"; mkdir "$1/etc"' _ "$root" ||
    fail "$root on $name is not ours"
  COPYFILE_DISABLE=1 tar cf - -C "$here/mac-runner" . | there tar xf - -C "$root/etc"
  machine prepare "$repository" "$floor" "$limit"

  trap take_off EXIT
  gh api -X POST "repos/$repository/actions/runners/registration-token" --jq .token | machine register "$name"
  machine start
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    row=$(runners)
    [[ $row != *" online "* ]] || break
    sleep 3
  done
  [[ $row == *" online "* ]] || fail "it does not come online: $(machine status)"
  machine proven || prove
  local tools=''
  if machine harmony; then tools=' harmony'; else echo "$name has no HarmonyOS tools: CI leaves its HarmonyOS builds out. \`setup\` with --harmony adds them"; fi
  gh variable set "$variable" -R "$repository" --body "$name$tools"
  trap - EXIT
  echo "$name is up: the next runs of CI use it. $(machine status)"
}

again="GitHub could not be asked, or still has $name: type \`down $host\` again, or CI may go on choosing it"
down_registration() {
  local rows id
  rows=$(runners) || return 1
  while read -r id _; do
    [[ -z $id ]] || gh api -X DELETE "repos/$repository/actions/runners/$id" >/dev/null || return 1
  done <<<"$rows"
  rows=$(runners) && [[ -z $rows ]]
}

down() {
  local reached=1 told=1 up
  # First, so that no run chooses it any more. The Mac is stopped whatever GitHub answers.
  up=$(mac_up) || told=
  if [[ $up == "$name" ]]; then gh variable delete "$variable" -R "$repository" || told=; fi
  there true || reached=
  if [[ -z $reached ]]; then
    # Its runner is turned away the next time it asks.
    echo "$name does not answer; it can only be taken off on GitHub" >&2
  elif installed; then
    machine stop ${now:+"$now"}
  fi
  down_registration || told=
  [[ -z $told ]] || echo "$name is off: CI runs on GitHub's machines"
  if [[ -n $purge ]]; then
    [[ -n $reached ]] || fail "$name does not answer; nothing is deleted there"
    if installed; then machine purge; fi
  fi
  [[ -n $told ]] || fail "$again"
}

status() {
  local row up
  up=$(mac_up)
  row=$(runners)
  row=${row#* }
  echo "CI may use: ${up:-no Mac of ours}"
  echo "GitHub sees $name: ${row:-not registered}"
  if ! there true; then
    echo "$name does not answer"
  elif installed; then
    echo "$name: $(machine status)"
  else
    echo "$name: nothing installed"
  fi
}

"$command"
