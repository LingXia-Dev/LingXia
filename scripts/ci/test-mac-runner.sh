#!/usr/bin/env bash
# Who gets our own Mac (scripts/ci/mac-runner), what a job may do there and what is left of it,
# against a fake GitHub and a fake runner. The sandbox and the supervisor need macOS: run this on a
# Mac after changing them; CI runs the rest.
set -euo pipefail

scripts=$(cd "$(dirname "$0")/mac-runner" && pwd)
fail() { echo "mac runner case failed: $*" >&2; exit 1; }
work=$(mktemp -d)
[[ $work == /*/?* && -d $work && ! -L $work ]] || fail "no temporary folder: '$work'"
readonly work
# Before anything is deleted, by this test or by what it runs: only below its own folder.
below() {
  local path
  (($#)) || fail "no path to delete"
  for path; do
    [[ $path == "$work"/?* && $path/ != */../* ]] || fail "not below the test's folder: '$path'"
  done
}
drop() { below "$@" && rm -rf "$@"; }
trap 'rm -rf "${work:?}"' EXIT

mkdir "$work/bin" "$work/etc" "$work/state"
fake() { cat >"$1" && chmod +x "$1"; } # FILE, the script on stdin
# Answers with the file for the asked address; without one it fails, as curl -f does.
fake "$work/bin/curl" <<'CURL'
#!/usr/bin/env bash
sleep "${SLOW:-0}"
address=${!#}
case $address in
  */cancel)
    [[ ! -e $FAKE/cancel-fails ]] || { rm "$FAKE/cancel-fails"; exit 22; }
    echo cancel >>"$FAKE/cancelled" ;;
  */workflows/ci.yml/runs\?status=in_progress*) cat "$FAKE/runs" 2>/dev/null || exit 22 ;;
  */workflows/ci.yml/runs\?status=queued*) cat "$FAKE/runs-queued" 2>/dev/null || echo '{"workflow_runs":[]}' ;;
  */workflows/*release*/runs\?status=*) cat "$FAKE/runs-release" 2>/dev/null || echo '{"workflow_runs":[]}' ;;
  */git/matching-refs/heads/release/*) cat "$FAKE/release-branches" 2>/dev/null || exit 22 ;;
  # `released` has "BRANCH TAG STATUS" lines.
  */compare/*) asked=${address##*/compare/}; asked=${asked%\?*}
    echo "{\"status\":\"$(awk -v b="${asked%...*}" -v t="${asked#*...}" '$1 == b && $2 == t { print $3 }' "$FAKE/released")\"}" ;;
  */runs/*/attempts/*/jobs\?*) attempt=${address%/jobs*}; cat "$FAKE/attempt-${attempt##*/}" 2>/dev/null || exit 22 ;;
  */runs/*/jobs\?*) run=${address%/jobs*}; cat "$FAKE/jobs-${run##*/}" 2>/dev/null || exit 22 ;;
esac
CURL
export FAKE=$work PATH="$work/bin:$PATH"

runs() { # ID...: the CI runs in progress
  echo "{\"workflow_runs\":[$(printf '{"id":%s}\n' "$@" | paste -sd, -)]}" >"$work/runs"
}
jobs() { # RUN [NAME STATUS LABEL]..., all of it started five minutes ago
  local run=$1 all='' started
  shift
  started=$(jq -nr 'now - 300 | todate')
  while (($#)); do
    all+=",{\"run_id\":$run,\"name\":\"$1\",\"status\":\"$2\",\"labels\":[\"$3\"],\"started_at\":\"$started\"}"
    shift 3
  done
  echo "{\"jobs\":[${all#,}]}" >"$work/jobs-$run"
}
pull() { # HEAD_REPOSITORY USER_TYPE
  echo "{\"pull_request\":{\"head\":{\"repo\":$1},\"user\":{\"type\":\"$2\"}}}" >"$work/event.json"
}
ours='{"full_name":"o/r"}'
trusted=(GITHUB_REPOSITORY=o/r GITHUB_ACTOR=dev GITHUB_EVENT_PATH="$work/event.json"
  GITHUB_EVENT_NAME=pull_request GITHUB_HEAD_REF=topic GITHUB_REF=refs/pull/1/merge GITHUB_RUN_ATTEMPT=1
  MAC_RUNNER='mac harmony' GH_TOKEN=t GITHUB_WORKFLOW_REF=o/r/.github/workflows/ci.yml@refs/pull/1/merge GITHUB_JOB=build-cli-macos)

all='build-cli-macos view-unit-tests rust-clippy macos sdk-apple ios view-corpus harmony-har'
asked=$all
plans() { # JOBS ENV...
  local want=$1 got
  shift
  # shellcheck disable=SC2086
  got=$(env "${trusted[@]}" GITHUB_STEP_SUMMARY="$work/plan-summary" "$@" bash "$scripts/plan.sh" $asked 2>"$work/said") || fail "plan.sh failed for $*"
  [[ $got == "jobs=${want:+ $want }" ]] || fail "wanted '$want', got '$got' for $* $asked: $(cat "$work/said")"
}
runs 1 2
jobs 1 Lint in_progress ubuntu-latest Old completed lingxia-mac
jobs 2
pull "$ours" User
plans "$all"
plans '' MAC_RUNNER= # no Mac is up
plans "${all% harmony-har}" MAC_RUNNER=mac # it has no HarmonyOS tools
grep -q 'left out, our Mac has no HarmonyOS tools: Harmony SDK HAR' "$work/said" || fail "nobody is told that the tools are missing"
plans "$all" GITHUB_EVENT_NAME=workflow_dispatch GITHUB_REF=refs/heads/topic
plans "$all" GITHUB_RUN_ATTEMPT=2 # it is asked only when every job runs again
plans '' GITHUB_EVENT_NAME=push GITHUB_REF=refs/heads/main
plans '' GITHUB_EVENT_NAME=workflow_dispatch GITHUB_REF=refs/heads/main
plans '' GITHUB_EVENT_NAME=workflow_dispatch GITHUB_REF=refs/heads/release/v1.0.0
plans '' GITHUB_HEAD_REF=release/v1.0.0
plans '' GITHUB_EVENT_NAME=merge_group
plans '' GITHUB_EVENT_NAME=pull_request_target
plans '' GITHUB_ACTOR='dependabot[bot]'
pull '{"full_name":"stranger/r"}' User && plans ''
pull null User && plans '' # the fork is deleted
pull "$ours" Bot && plans ''
pull "$ours" User

asked='ios runner build-cli-macos showcase-automation' && plans 'build-cli-macos ios' # its order, not the caller's
asked=$all
# Another run: its plan is the name of its watch, and a job of it that waits for another is not listed.
full='Our Mac: build-cli-macos view-unit-tests rust-clippy macos '
jobs 2 "$full" queued ubuntu-latest
plans 'build-cli-macos view-unit-tests rust-clippy' # 36 minutes before it
grep -q 'left out, ours would need 66 minutes: Harmony SDK HAR' "$work/said" || fail "a HAR without a machine is not named"
jobs 2 "$full" in_progress ubuntu-latest 'Build CLI (macos)' completed lingxia-mac 'View unit tests' in_progress lingxia-mac Clippy queued lingxia-mac
plans 'build-cli-macos view-unit-tests rust-clippy macos sdk-apple' # 20: of eight minutes three are left
asked='build-cli-macos view-unit-tests rust-clippy macos ios view-corpus harmony-har'
jobs 2 'Our Mac: view-unit-tests view-corpus ' in_progress ubuntu-latest 'View corpus' in_progress lingxia-mac
plans "$asked" # 9: a job over its time counts one minute
asked=$all
# What moved to GitHub's machines is no work for ours, nor what a finished watch never saw asked for.
jobs 2 "$full" completed ubuntu-latest 'View unit tests' queued macos-latest Clippy completed lingxia-mac
plans "$all"
# What still waits for ours is, watched or not.
jobs 2 "$full" completed ubuntu-latest example-macos queued lingxia-mac
plans 'build-cli-macos view-unit-tests rust-clippy macos sdk-apple ios'
jobs 2
jobs 3 "$full" in_progress ubuntu-latest
echo '{"workflow_runs":[{"id":3}]}' >"$work/runs-queued"
plans 'build-cli-macos view-unit-tests rust-clippy' # GitHub calls a run queued though a job of it works
jobs 2 "$full" in_progress ubuntu-latest
plans '' # two runs before it
echo '<html>' >"$work/runs-queued" && plans ''
drop "$work/runs-queued"
drop "$work/jobs-2" && plans ''
echo '<html>' >"$work/jobs-2" && plans ''
echo '<html>' >"$work/runs" && plans ''
drop "$work/runs" && plans ''

# Ordinary pull requests have no other Mac. The summary lists only the omitted jobs.
rust='build-cli-macos view-unit-tests rust-clippy view-corpus'
pr_plan() { # TAKEN OMITTED REASON ENV...
  : >"$work/plan-summary"
  plans "$1" PR_MAC="$rust" "${@:4}"
  if [[ -z $2 ]]; then
    [[ ! -s $work/plan-summary ]] || fail "nothing is missing: $(cat "$work/plan-summary")"
  else
    [[ $(cat "$work/plan-summary") == "Our Mac skips $2 ("*"$3"*")." ]] || fail "wrong summary: $(cat "$work/plan-summary")"
  fi
}
pr_plan '' "$rust" 'does not say' # no queue information
runs 1 2
jobs 2
pr_plan "$rust" '' ''
pr_plan '' "$rust" 'off' MAC_RUNNER=
pull '{"full_name":"stranger/r"}' User && pr_plan '' "$rust" 'fork'
pull "$ours" Bot && pr_plan '' "$rust" 'bot'
pull "$ours" User && pr_plan '' "$rust" 'bot' GITHUB_ACTOR='dependabot[bot]'
jobs 2 "$full" queued ubuntu-latest
pr_plan 'build-cli-macos view-unit-tests rust-clippy' view-corpus queue
jobs 2 "Our Mac: ${all% view-corpus harmony-har} " queued ubuntu-latest # 54 minutes
pr_plan rust-clippy 'build-cli-macos view-unit-tests view-corpus' queue
plans '' PR_MAC='build-cli-macos view-corpus'
jobs 2 "Our Mac: $all " queued ubuntu-latest
pr_plan '' "$rust" queue

cp "$scripts/rules.sh" "$scripts/job-started.sh" "$work/etc"
echo REPOSITORY=o/r >"$work/etc/settings"
# Under a Worker that goes on whatever the hook says, as GitHub's does with some steps.
hook() {
  : >"$work/steps"
  # shellcheck disable=SC2016
  { env "${trusted[@]}" GO_SECONDS=1 SAY_SECONDS=0 "$@" bash -c 'bash "$1" >/dev/null; result=$?; echo step >>"$2"; exit "$result"' \
    _ "$work/etc/job-started.sh" "$work/steps"; } 2>/dev/null && return
  [[ ! -s $work/steps ]] || fail "a refused job runs its next step"
  return 1
}
hook && fail "a job starts before the build lock is held"
: >"$work/state/go"
hook || fail "a trusted job is refused"
for job in $all; do hook GITHUB_JOB="$job" || fail "the hook refuses $job"; done
for job in runner showcase-automation macos-screen rust-test cli 'macos 10' build-cli '' ' '; do
  hook GITHUB_JOB="$job" && fail "a job not in the rules is taken: '$job'"
done
hook GITHUB_EVENT_NAME=push GITHUB_REF=refs/heads/main && fail "a job of main is taken"
hook GITHUB_REPOSITORY=o/other && fail "another repository is served"
hook GITHUB_WORKFLOW_REF=o/r/.github/workflows/new.yml@refs/heads/main && fail "another workflow is taken"
pull '{"full_name":"stranger/r"}' User
hook && fail "a fork's job is taken"
pull "$ours" User

# The SDK release: one job of it, from a tag on main or a release branch.
echo '[{"ref":"refs/heads/release/0.1"}]' >"$work/release-branches"
cat >"$work/released" <<'END'
refs/heads/main refs/tags/lingxia-sdk-v1.0.0 behind
refs/heads/main refs/tags/lingxia-sdk-v1.1.0 identical
refs/heads/main refs/tags/lingxia-cli-v1.0.0 behind
refs/heads/main refs/tags/lingxia-sdk-v0.1.9 diverged
refs/heads/release/0.1 refs/tags/lingxia-sdk-v0.1.9 behind
refs/heads/main refs/tags/lingxia-sdk-v2.0.0 ahead
refs/heads/release/0.1 refs/tags/lingxia-sdk-v2.0.0 diverged
refs/heads/main topic behind
END
releases() { # WORKFLOW JOB REF TAG ENV...
  echo "{\"inputs\":{\"tag\":\"$4\"}}" >"$work/release.json"
  printf '%s\n' GITHUB_ACTOR='github-actions[bot]' GITHUB_EVENT_NAME=workflow_dispatch GITHUB_EVENT_PATH="$work/release.json" \
    GITHUB_REF="$3" GITHUB_WORKFLOW_REF="o/r/.github/workflows/$1@$3" GITHUB_JOB="$2" "${@:5}" >"$work/release-env"
  release=()
  while IFS= read -r line; do release+=("$line"); done <"$work/release-env"
}
release_plan() { env "${trusted[@]}" "${release[@]}" GITHUB_JOB=guard GITHUB_STEP_SUMMARY="$work/summary" "$@" bash "$scripts/plan-release.sh" 2>"$work/said"; }
released() { # yes|no WHAT: the plan and the hook say the same
  local planned=no taken=no
  [[ $(release_plan) != mac=true ]] || planned=yes
  hook "${release[@]}" && taken=yes
  [[ $planned == "$1" && $taken == "$1" ]] || fail "$2: planned $planned, taken $taken: $(cat "$work/said")"
  [[ $1 == yes ]] || grep -q '^::warning::Released without the HarmonyOS SDK: ' "$work/said" || fail "$2: nobody is told"
}
main=refs/heads/main
mkdir -p "$work/work/r/r" "$work/tmp"
trusted+=(GITHUB_WORKSPACE="$work/work/r/r" TMPDIR="$work/tmp")
releases sdk-release.yml harmony $main lingxia-sdk-v1.0.0; released yes "an SDK release"
releases sdk-release.yml harmony $main lingxia-sdk-v1.1.0; released yes "the newest commit of main"
releases sdk-release.yml harmony refs/heads/release/0.1 lingxia-sdk-v0.1.9; released yes "a release of an older line"
releases sdk-release.yml harmony refs/tags/lingxia-sdk-v1.0.0 '' GITHUB_EVENT_NAME=push; released yes "a pushed tag"
releases sdk-release.yml harmony refs/tags/lingxia-sdk-v2.0.0 '' GITHUB_EVENT_NAME=push; released no "a pushed tag beside main"
releases sdk-release.yml harmony $main lingxia-sdk-v2.0.0; released no "a tag that is not on main"
releases sdk-release.yml harmony $main lingxia-sdk-v3.0.0; released no "a tag that is not there"
releases sdk-release.yml harmony $main topic; released no "a branch in place of a tag"
releases sdk-release.yml harmony $main ''; released no "no tag"
releases sdk-release.yml harmony $main lingxia-cli-v1.0.0; released no "another component's tag"
releases sdk-release.yml harmony refs/heads/topic lingxia-sdk-v1.0.0; released no "a branch's own release workflow"
releases sdk-release.yml harmony $main lingxia-sdk-v1.0.0 GITHUB_EVENT_NAME=pull_request; released no "a pull request's release"
releases sdk-release.yml harmony $main lingxia-sdk-v1.0.0 GITHUB_WORKFLOW_REF=o/r/.github/workflows/sdk-release.yml@refs/heads/topic; released no "a workflow of another branch"
for job in apple android publish guard harmony-watch build-cli-macos harmony-har ''; do
  releases sdk-release.yml "$job" $main lingxia-sdk-v1.0.0
  hook "${release[@]}" && fail "a job of the SDK release that is not ours is taken: '$job'"
done
for workflow in release-cli.yml npm-release.yml crates-release.yml create-release-tag.yml ci-continue.yml website.yml; do
  releases "$workflow" harmony $main lingxia-sdk-v1.0.0; released no "$workflow"
done
hook GITHUB_JOB=harmony && fail "CI has the job of the release"
releases sdk-release.yml harmony $main lingxia-sdk-v1.0.0
[[ $(release_plan MAC_RUNNER=) == mac=false ]] || fail "a release waits for a Mac that is off"
grep -q 'our Mac is off' "$work/summary" || fail "the summary does not say what is missing"
[[ $(release_plan MAC_RUNNER=mac) == mac=false ]] || fail "a release waits for a Mac without the tools"
# GitHub does not answer.
drop "$work/release-branches"; released no "a silent GitHub"
echo '[]' >"$work/release-branches"; released yes "no release branch at all"

# It meets nothing that others left. A CI job does: its checkout keeps the times of its files.
mkdir -p "$work"/work/{_tool/node,_actions,_temp,.cargo,r/.cargo,r/r/.git} "$work/tmp/x"
: >"$work/tmp/dotnet-diagnostic-1"
hook || fail "a trusted job is refused"
[[ -e $work/work/r/r/.git && -e $work/work/_tool/node ]] || fail "a CI job loses what is kept for it"
chmod 000 "$work/work/r/r/.git"
hook "${release[@]}" || fail "a release is refused"
[[ $(cd "$work/work" && find . -mindepth 1 | sort | xargs) == "./_actions ./_temp ./r ./r/r" && $(ls -A "$work/tmp") == dotnet-diagnostic-1 ]] ||
  fail "a release meets what other jobs left"
mkdir "$work/work/r/r/stuck"
fake "$work/bin/rm" <<<$'#!/bin/sh\nexit 1'
hook "${release[@]}" && fail "a release goes on beside what could not be deleted"
/bin/rm "$work/bin/rm"
drop "$work/work"

drop "$work/etc/settings"
hook && fail "a hook without its settings lets the job run"
echo REPOSITORY=o/r >"$work/etc/settings"
echo "echo \"\$MISTAKE\"" >>"$work/etc/rules.sh"
hook && fail "a hook with a mistake lets the job run"

# A lock file: only packages and versions the base has go to our Mac.
locks=$work/locks
packages() ( # WANTED WHAT, on the change a function `change` makes
  rm -rf "${locks:?}" && mkdir "$locks" && cd "$locks" || exit 1
  git init -q -b main . && git config user.name t && git config user.email t@t && git config commit.gpgsign false
  printf '[[package]]\nname = "a"\nversion = "1.0.0"\nsource = "registry"\nchecksum = "11"\n\n[[package]]\nname = "ours"\nversion = "0.1.0"\ndependencies = [\n]\n' >Cargo.lock
  echo '{}' >package-lock.json
  git add . && git commit -qm base && git switch -qc topic
  change && git commit -qam topic && git switch -q main
  [[ $1 == dispatch ]] || git merge -q --no-ff --no-edit topic
  bash "$scripts/new-packages.sh" 2>/dev/null
)
wants() { [[ $(packages "$2") == "new=$1" ]] || fail "$3: wanted new=$1"; }
change() { sed -i.old 's/^dependencies = \[$/&\n "a",/' Cargo.lock; }
wants false merge "a crate starts to use a package that is there"
wants true dispatch "no merge commit"
change() { sed -i.old 's/1\.0\.0/1.0.1/; s/11/22/' Cargo.lock; }
wants true merge "a new version"
change() { sed -i.old 's/11/22/' Cargo.lock; }
wants true merge "other contents of the same version"
change() { printf '\n[[package]]\nname = "b"\nversion = "1.0.0"\n' >>Cargo.lock; }
wants true merge "a new package"
change() { echo '{"x":1}' >package-lock.json; }
wants true merge "npm"

# ci.yml: which jobs ask for our label, who chooses and when, and what such a job is given.
# shellcheck source=mac-runner/rules.sh
source "$scripts/rules.sh"
[[ $(awk '{ sum += $2 } END { print sum }' <<<"$MAC_JOBS") -le $MAC_QUEUE_MINUTES ]] || fail "one run alone is too much for our Mac"
ruby -ryaml - "$scripts/../../.." "$MAC_RUNNER_LABEL" "$MAC_JOBS" "$MAC_RELEASE_JOB" "$MAC_RELEASE_NAME" <<'RUBY' || fail "ci.yml and the rules disagree"
root, label, table, mine, mine_name = ARGV
jobs = YAML.load_file("#{root}/.github/workflows/ci.yml")['jobs']
bad = []
needs = ->(job) { [jobs[job]['needs']].flatten.compact }
known = table.lines.map { |line| line.chomp.split(' ', 3) }.map { |job, _, name| [job, name] }.to_h
ours = jobs.select { |_, job| job['runs-on'].to_s =~ /#{label}|self-hosted/ }.keys
bad << "our Mac is asked for by #{ours}" unless ours.sort == known.keys.sort
# Every action a job names, those of our own composite actions included.
uses = lambda do |steps|
  steps.flat_map do |step|
    action = step['uses'] or next []
    next [action] unless action.start_with?('./')
    uses.(YAML.load_file("#{root}/#{action}/action.yml")['runs']['steps'])
  end
end
plan = jobs['mac']['steps'].find { |step| step['id'] == 'plan' }
bad << 'ordinary pull requests use the full job list' unless plan['env']['PR_MAC'] == '${{ needs.changes.outputs.pr_mac }}'
bad << 'a skipped Format skips the plan' unless jobs['mac']['if'].include?("!failure() && !cancelled()") &&
  jobs['mac']['if'].include?("needs.changes.outputs.pr_mac != ''")
known.each do |job, name|
  bad << "#{job} is called #{jobs[job]['name']}, not #{name}" unless jobs[job]['name'] == name
  bad << "#{job} goes elsewhere than the plan says" unless jobs[job]['runs-on'] ==
    "${{ needs.mac.outputs.attempt == github.run_attempt && contains(needs.mac.outputs.jobs, ' #{job} ') && '#{label}' || 'macos-latest' }}" ||
    # GitHub's have no HarmonyOS tools: skipped where it is not planned.
    (job == 'harmony-har' && jobs[job]['runs-on'] == label && jobs[job]['if'] ==
      "${{ needs.mac.outputs.attempt == github.run_attempt && contains(needs.mac.outputs.jobs, ' harmony-har ') }}")
  if job != 'harmony-har'
    condition = jobs[job]['if']
    bad << "#{job} can ask for a hosted Mac on a pull request or retry" unless
      condition.start_with?('!failure() && !cancelled() && ') && condition.include?("((needs.changes.outputs.full == 'true' && ") &&
      condition.end_with?("needs.mac.outputs.attempt == github.run_attempt && contains(needs.mac.outputs.jobs, ' #{job} ')))")
  end
  bad << "#{job} does not know the plan" unless needs.(job).include?('mac')
  bad << "#{job} can take our Mac before the CLI" unless job == 'build-cli-macos' || needs.(job).include?('build-cli-macos')
  bad << "#{job} is never planned" unless plan['env']['JOBS'] =~ /(?<![\w-])#{job}(?![\w-])/
  bad << "#{job} is given a secret" if jobs[job].to_s =~ /secrets\b/
  loose = uses.(jobs[job]['steps']).reject { |action| action =~ /@\h{40}\z/ }
  bad << "#{job} runs movable actions: #{loose.uniq}" unless loose.empty?
  steps = jobs[job]['steps']
  bad << "#{job} does not prepare our Mac" unless steps[0]['uses'].start_with?('actions/checkout@') && steps[1]['uses'] == './.github/actions/mac-machine'
  steps.select { |step| step['uses'].to_s.include?('rust-cache') }.each do |step|
    bad << "#{job} hands our Mac's cache to GitHub" unless step['if'] == "${{ runner.environment == 'github-hosted' }}"
  end
  # A window or a port does not work there.
  bad << "#{job} opens a window or a port" if steps.to_s =~ /pip_viewer|cancelled_navigation|control-security-gates\.sh apple|run-macos-showcase|--visual/
end
mac = jobs['mac']
%w[fmt workflow-lint].each { |quick| bad << "the plan does not wait for #{quick}" unless needs.('mac').include?(quick) }
bad << 'new package versions run on our Mac first' unless plan['if'] ==
  "${{ steps.checkout.outcome == 'success' && (needs.changes.outputs.dependencies != 'true' || steps.packages.outputs.new == 'false') }}"
bad << 'the plan cannot see the base' unless mac['steps'][0].dig('with', 'fetch-depth').to_i == 2
bad << 'the plan does not know whether our Mac is up' unless plan['env']['MAC_RUNNER'] == '${{ vars.MAC_RUNNER }}'
bad << 'a failed plan assigns jobs' unless mac['outputs']['jobs'] == "${{ steps.plan.outcome == 'success' && steps.plan.outputs.jobs || '' }}"
bad << 'the plan does not say for which attempt it is' unless mac['outputs']['attempt'] == '${{ github.run_attempt }}'
gated = needs.('ci-success')
bad << "CI Success does not wait for #{(['mac', 'macos-screen'] + known.keys) - gated}" unless ((['mac', 'macos-screen'] + known.keys) - gated).empty?
bad << 'a slow GitHub skips every macOS job' unless plan['timeout-minutes'].to_i.between?(1, mac['timeout-minutes'] - 1)
watch = jobs['mac-watch']
bad << 'the watch counts before the plan' unless needs.('mac-watch') == ['mac']
bad << 'the watch is skipped with a job before it' unless watch['if'] ==
  "${{ !failure() && !cancelled() && needs.mac.outputs.attempt == github.run_attempt && needs.mac.outputs.jobs != '' }}"
bad << 'other runs cannot read the plan' unless watch['name'] == 'Our Mac:${{ needs.mac.outputs.jobs }}'
bad << 'the watch watches something else' unless watch['steps'].last['env']['JOBS'] == '${{ needs.mac.outputs.jobs }}'
# What may cancel runs stays where no package of a pull request has run.
jobs.each do |name, job|
  next unless job['permissions'].to_s.include?('write')
  steps = job['steps'].map { |step| step['uses'] || step['run'][/mac-runner\/\w+\.sh/] }
  bad << "#{name} runs more than our scripts beside a token that writes" unless
    job['runs-on'] == 'ubuntu-latest' && steps.first.start_with?('actions/checkout@') && steps.drop(1).all? { |step| step&.start_with?('mac-runner/') }
end
jobs.each do |name, job|
  job['steps'].each do |step|
    given = step.to_s[/\S*[^{]*secrets\.LINGXIA_CLOUD_CLIENT_TOKEN/] or next
    bad << "#{name} has the cloud token beside our Mac's output" unless given.include?("needs.mac.outputs.jobs == '' &&")
  end
end
# The other workflows: who asks for our label, and what that job is given.
Dir["#{root}/.github/workflows/*.yml"].each do |file|
  next if File.basename(file) == 'ci.yml'
  others = YAML.load_file(file)['jobs']
  asks = others.select { |_, job| job['runs-on'].to_s =~ /#{label}|self-hosted/ }.keys
  release = File.basename(file) == 'sdk-release.yml'
  bad << "#{file} asks for our Mac in #{asks}" unless asks == (release ? [mine] : [])
  next unless release
  job = others[mine]
  here = "#{File.basename(file)}, #{mine}"
  bad << "#{here}: its name is not the one in the rules" unless job['name'] == mine_name
  bad << "#{here}: it does not wait for the plan" unless job['if'] == "${{ needs.guard.outputs.mac == 'true' && needs.guard.outputs.attempt == github.run_attempt }}" &&
    others['guard']['outputs'] == { 'mac' => '${{ steps.mac.outputs.mac }}', 'attempt' => '${{ github.run_attempt }}' }
  bad << "#{here}: its token can write" unless job['permissions'] == { 'contents' => 'read' }
  bad << "#{here}: it is given a secret" if job.to_s =~ /secrets\b|github\.token/
  bad << "#{here}: it uses a cache" if job.to_s =~ /cache/
  loose = uses.(job['steps']).reject { |action| action =~ /@\h{40}\z/ }
  bad << "#{here}: movable actions #{loose.uniq}" unless loose.empty?
  own = job['steps'][0]['run'].to_s
  bad << "#{here}: no home and target of its own first" unless own.include?('HOME=$TMPDIR/release/home') && own.include?('LINGXIA_CI_TARGET=$TMPDIR/release/target')
  bad << "#{here}: a branch can pass for the tag" unless job['steps'][1].dig('with', 'ref').include?('refs/tags/')
  bad << "#{here}: the checkout keeps the token" unless job['steps'][1].dig('with', 'persist-credentials') == false
  watch, out = others['harmony-watch'], others['harmony-left-out']
  bad << "#{here}: nobody watches it" unless watch['if'] == job['if'] && watch['needs'] == job['needs'] &&
    watch['steps'].last['env']['RELEASE'] == 1
  bad << "#{here}: it cannot be taken back" unless out['concurrency'] == { 'group' => job.dig('concurrency', 'group'), 'cancel-in-progress' => true } &&
    out['needs'] == 'harmony-watch' && out['if'] == "${{ needs.harmony-watch.outputs.gone == 'true' }}"
  publish = others['publish']
  bad << "#{here}: publishing does not wait for it" unless [mine, 'harmony-watch'].all? { |name| publish['needs'].include?(name) }
  bad << "#{here}: publishing is skipped with it" unless publish['if'].include?('always()')
  bad << "#{here}: published on another machine" unless publish['runs-on'] == 'ubuntu-latest'
end
abort bad.join("\n") unless bad.empty?
RUBY

# What CI Success and the SDK release make of a HarmonyOS job that is not green.
step() { # WORKFLOW JOB NAME: the step's script
  ruby -ryaml -e 'puts YAML.load_file(ARGV[0])["jobs"][ARGV[1]]["steps"].find { |step| step["name"] == ARGV[2] }["run"]' \
    "$scripts/../../../.github/workflows/$1" "$2" "$3"
}
gate=$(step ci.yml ci-success 'Every gating job succeeded or was not needed')
for result in success skipped failure cancelled; do
  got=no
  GITHUB_RUN_ATTEMPT=1 NEEDS="{\"rust-clippy\":{\"result\":\"$result\"}}" bash -e -c "$gate" >/dev/null && got=yes
  case $result in
    success | skipped) [[ $got == yes ]] || fail "CI Success rejects Clippy: $result" ;;
    *) [[ $got == no ]] || fail "CI Success accepts Clippy: $result" ;;
  esac
done
NEEDS='{"changes":{"result":"success","outputs":{"full":"false"}},
  "mac":{"result":"success","outputs":{"attempt":"1","jobs":" build-cli-macos view-unit-tests rust-clippy "}},
  "build-cli-macos":{"result":"success"},"view-unit-tests":{"result":"skipped"},"rust-clippy":{"result":"skipped"}}' \
  GITHUB_STEP_SUMMARY="$work/retry-summary" GITHUB_RUN_ATTEMPT=2 bash -e -c "$gate"
grep -q 'skips view-unit-tests rust-clippy (retry' "$work/retry-summary" || fail "missing retry summary"
har=$(step ci.yml ci-success 'No HarmonyOS package that failed or lost its Mac')
accepts() { # yes|no WHAT ATTEMPT RUNNER CONCLUSION, the HAR of attempt 1
  local got=no
  if [[ $4 == silent ]]; then rm -f "${work:?}/attempt-1"; else
    echo "{\"jobs\":[{\"name\":\"Harmony SDK HAR\",\"runner_name\":\"$4\",\"conclusion\":\"$5\"}]}" >"$work/attempt-1"
  fi
  env FULL=true GITHUB_API_URL=https://x GITHUB_REPOSITORY=o/r GITHUB_RUN_ID=1 GITHUB_RUN_ATTEMPT="$3" PLANNED=1 GH_TOKEN=t \
    bash -eo pipefail -c "$har" >/dev/null 2>&1 && got=yes
  [[ $got == "$1" ]] || fail "CI Success accepts the HAR: $got for $2"
}
accepts yes "one that never got our Mac" 2 '' cancelled
accepts no "one that failed" 2 mac failure
accepts no "one that lost our Mac" 3 mac failure
accepts no "one that ran out of time" 2 mac cancelled
accepts no "a silent GitHub" 2 silent ''
# A retry after the watch cancels a queued job keeps a real failure red.
for case in ':cancelled:yes' ':skipped:yes' mac:success:yes mac:failure:no; do
  IFS=: read -r runner result want <<<"$case"
  jq -n --arg runner "$runner" --arg result "$result" '{jobs: [
    {name:"Clippy", labels:["lingxia-mac"], runner_name:$runner, conclusion:$result},
    {name:"Check", labels:["ubuntu-latest"], runner_name:"linux", conclusion:"cancelled"}]}' >"$work/attempt-1"
  got=no
  env FULL=false GITHUB_API_URL=https://x GITHUB_REPOSITORY=o/r GITHUB_RUN_ID=1 GITHUB_RUN_ATTEMPT=2 PLANNED=1 GH_TOKEN=t \
    bash -eo pipefail -c "$har" >/dev/null 2>&1 && got=yes
  [[ $got == "$want" ]] || fail "CI Success accepts earlier Clippy: $got for $case"
done
publish=$(step sdk-release.yml publish 'Verify selected SDK builds succeeded')
for case in success::yes skipped::yes cancelled:true:yes abandoned:true:yes failure::no failure:true:no cancelled::no; do
  IFS=: read -r result gone wanted <<<"$case"
  got=no
  env ANDROID_INPUT=true ANDROID_RESULT=success APPLE_INPUT=true APPLE_RESULT=success EVENT_NAME=workflow_dispatch HARMONY_INPUT=true \
    HARMONY_RESULT="$result" HARMONY_GONE="$gone" GITHUB_STEP_SUMMARY="$work/summary" bash -e -c "$publish" >"$work/said" && got=yes
  [[ $got == "$wanted" ]] || fail "the SDK release publishes: $got, with a HarmonyOS job that is $result (gone: ${gone:-no})"
  [[ $got == no || $result == success ]] || grep -q '^::warning::Released without' "$work/said" || fail "the SDK release is silent about the missing part"
done

watches() {
  drop "$work/cancelled"
  env GITHUB_REPOSITORY=o/r GITHUB_RUN_ID=1 JOBS=' build-cli-macos ios ' GH_TOKEN=t WATCH_EVERY=1 WATCH_OTHERS_SECONDS=1 \
    WATCH_GONE_SECONDS=3 WATCH_WAIT_SECONDS=6 bash "$scripts/watch.sh" >"$work/log"
}
cli='Build CLI (macos)'
runs 1 2
jobs 2
jobs 1 "$cli" completed lingxia-mac example-ios in_progress lingxia-mac 'View corpus' queued lingxia-mac
watches || fail "jobs our Mac has taken are not left alone"
[[ ! -e $work/cancelled ]] || fail "a running job is cancelled"
jobs 1 "$cli" completed macos-latest example-ios completed lingxia-mac
watches || fail "a job that is skipped or done is waited for"
# Nothing runs on our Mac, and it does not take the job either: it is gone.
jobs 1 Other in_progress ubuntu-latest "$cli" queued lingxia-mac
watches && fail "a job without a Mac is waited for"
[[ -e $work/cancelled ]] || fail "a job without a Mac is not cancelled"
grep -q '^[12]s, ' "$work/log" || fail "a Mac gone for a moment ends the run"
grep -q '^[56]s, ' "$work/log" && fail "a Mac that is gone is waited for as if it worked"
grep -q "Our Mac did not take: $cli\\." "$work/log" || fail "nobody is told which job it was"
grep -q 'gh run rerun 1 --failed -R o/r' "$work/log" || fail "nobody is told how the run goes on"
grep -q 'mac-runner.sh down' "$work/log" || fail "nobody is told how to keep the next runs from it"
# The first job is done, the Mac goes away before the second.
jobs 1 "$cli" completed lingxia-mac example-ios queued lingxia-mac
watches && fail "a Mac that goes away after its first job is waited for"
grep -q '^[56]s, ' "$work/log" && fail "a Mac that goes away after its first job is waited for as if it worked"
# Not gone: it works for this run, the next job is not asked for yet, or GitHub does not answer.
for state in "$cli:in_progress:lingxia-mac:example-ios:queued:lingxia-mac" "$cli:in_progress:macos-latest" none; do
  IFS=: read -ra state <<<"$state"
  if [[ ${state[0]} == none ]]; then drop "$work/jobs-1"; else jobs 1 "${state[@]}"; fi
  watches && fail "the watch ends too early: ${state[*]}"
  grep -q '^[56]s, ' "$work/log" || fail "a Mac that is there passes for gone: ${state[*]}"
  grep -q 'works for others' "$work/log" && fail "the watch asks about other runs without need: ${state[*]}"
done
# It works for another run, whatever GitHub calls that run.
jobs 1 "$cli" queued lingxia-mac
jobs 3 Theirs in_progress lingxia-mac
echo '{"workflow_runs":[{"id":3}]}' >"$work/runs-queued"
watches && fail "a job is waited for without end"
grep -q '^[56]s, ' "$work/log" || fail "a job behind one of a queued run is not waited for"
drop "$work/runs-queued"
jobs 2 Theirs in_progress lingxia-mac
: >"$work/cancel-fails"
watches && fail "a job is waited for without end"
grep -q '^[56]s, ' "$work/log" || fail "a job behind another one is not waited for"
[[ -e $work/cancelled ]] || fail "a cancel that fails is not repeated"
began=$SECONDS
SLOW=1 watches && fail "a job is waited for without end"
((SECONDS - began <= 16)) || fail "a slow GitHub stretches the wait to $((SECONDS - began))s"

# A release is not ended but told, and CI sees that our Mac works for a release.
jobs 1 'SDK / HarmonyOS' queued lingxia-mac
jobs 2
: >"$work/output"
watch_release() {
  : >"$work/output"
  env GITHUB_REPOSITORY=o/r GITHUB_RUN_ID=1 RELEASE=1 GH_TOKEN=t GITHUB_OUTPUT="$work/output" WATCH_EVERY=1 WATCH_OTHERS_SECONDS=1 \
    WATCH_GONE_SECONDS=3 WATCH_WAIT_SECONDS=6 bash "$scripts/watch.sh" >"$work/log" || fail "the watch of a release fails"
}
drop "$work/cancelled"
watch_release
[[ $(cat "$work/output") == gone=true && ! -e $work/cancelled ]] || fail "a release waits for a Mac that is gone, or is cancelled"
jobs 1 'SDK / HarmonyOS' in_progress lingxia-mac
watch_release
[[ ! -s $work/output ]] || fail "a release whose job runs is told that our Mac is gone"
jobs 1 "$cli" queued lingxia-mac
jobs 4 'SDK / HarmonyOS' in_progress lingxia-mac
echo '{"workflow_runs":[{"id":4}]}' >"$work/runs-release"
watches && fail "a job is waited for without end"
grep -q '^[56]s, ' "$work/log" || fail "a Mac that builds a release passes for gone"
drop "$work/runs-release"

# Disk: nothing goes while there is room, then the least useful profile first.
kept=$work/kept
fill() {
  drop "$kept"
  mkdir -p "$kept"/{lingxia,debug,aarch64-apple-ios/debug,release}
}
fill && below "$kept" && bash "$scripts/prune.sh" "$kept" 0 1000 >/dev/null 2>&1
[[ -e $kept/lingxia ]] || fail "kept output is deleted with room left"
fill && below "$kept" && bash "$scripts/prune.sh" "$kept" 999999 1000 >/dev/null 2>&1
[[ -d $kept && -z $(ls -A "$kept") ]] || fail "a full disk leaves kept output behind"

# After a job: tracked files keep their time, everything else goes.
repo=$work/repo
git init -q "$repo"
echo kept >"$repo/tracked"
echo target >"$repo/.gitignore"
git -C "$repo" add . && git -C "$repo" -c user.name=t -c user.email=t@t commit -qm t
touch -t 202001010000 "$repo/tracked"
fill && ln -s "$kept" "$repo/target" && echo x >"$repo/leftover"
mkdir -p "$work/home" "$work/tmp"
printf 'FLOOR_GB=0\nLIMIT_GB=1000\n' >"$work/etc/settings"
cp "$scripts/job-completed.sh" "$scripts/prune.sh" "$work/etc"
below "$repo" "$work/tmp" "$kept"
env HOME="$work/home" TMPDIR="$work/tmp" GITHUB_WORKSPACE="$repo" LINGXIA_CI_TARGET="$kept" bash "$work/etc/job-completed.sh" >/dev/null 2>&1
[[ $(find "$repo" -mindepth 1 -maxdepth 1 -exec basename {} \; | sort | xargs) == ".git .gitignore tracked" ]] || fail "a job leaves files behind"
[[ $repo/tracked -ot $scripts/rules.sh && -e $kept/debug ]] ||
  fail "the end hook kept or lost the wrong things"

# What a job leaves running, in a made-up process table: 501 is the runner's user, 60 the supervisor.
# shellcheck source=mac-runner/account.sh
source "$scripts/account.sh"
cat >"$work/processes" <<'TABLE'
1 0 0
40 1 501
50 40 501
60 50 501
61 60 501
62 61 501
70 1 501
71 70 501
80 1 0
81 80 0
82 81 501
83 82 501
90 1 502
91 90 501
TABLE
# 40, 50: what 60 descends from. 61, 62: what it started. 82, 83: an ssh session under root's sshd.
[[ $(leftovers 60 501 <"$work/processes" | sort -n | xargs) == "70 71" ]] || fail "the wrong processes count as leftovers"

# No process is ended here: `kill` writes down, and `ps` answers from the table.
ends() ( # GROUPS
  id() { if [[ $1 == -u ]]; then echo 501; else echo "$groups"; fi; }
  ps() { sed "s/^60 /$$ /; s/ 60 / $$ /" "$work/processes"; }
  kill() { echo "${@:2}" >>"$work/ended"; sed -i.old -e '/^7[01] /d' "$work/processes"; }
  sleep() { :; }
  groups=$1
  : >"$work/ended"
  end_leftovers
  sort -n "$work/ended" | xargs
)
[[ -z $(ends "staff admin") ]] || fail "the processes of somebody who administers the Mac are ended"
[[ $(ends staff | xargs -n1 | sort -n | xargs) == "70 71" ]] || fail "a leftover stays"

# On the Mac, with a recorder in place of what ends processes.
mac=$work/mac
install_mac() {
  mkdir -p "$mac"/{app/bin,state,target,tmp}
  cp -R "$scripts" "$mac/etc"
  cat >"$mac/etc/account.sh" <<REC
administers() { [[ -e "$work/admin" ]]; }
end_leftovers() { echo ended >>"$work/order"; }
unwalled() { nc; }
REC
  printf 'REPOSITORY=o/r\nFLOOR_GB=0\nLIMIT_GB=1000\nLOCK=\nJOBS=1\n' >"$mac/etc/settings"
}
install_mac
: >"$work/order"
bash "$mac/etc/machine.sh" stop
[[ $(xargs <"$work/order") == ended ]] || fail "\`down\` leaves running what a killed supervisor left"

fake "$work/bin/nc" <<<'#!/bin/sh' # it reaches ssh
fake "$work/bin/uname" <<'SH'
#!/bin/sh
if [ "$1" = -s ]; then echo Darwin; else echo arm64; fi
SH
said=$(bash "$mac/etc/machine.sh" prepare o/r 1 1 '' 2>&1) && fail "it goes up without its firewall rule"
[[ $said == *"firewall rule for"*"is off"* ]] || fail "it refuses for another reason: $said"
printf '#!/bin/sh\nexit 1\n' >"$work/bin/nc" # it does not
drop "$work/bin/uname"

# `up` and `down` from here. GitHub and the Mac are fakes; what is asked of them is written down.
main=$work/main
git init -q -b main "$main"
mkdir -p "$main/scripts/ci"
cp -R "$scripts" "$scripts.sh" "$main/scripts/ci"
# Its folder on the Mac is one of this test's.
sed -i.old "s|^root=/Users/Shared/.*|root=$work/shared|" "$main/scripts/ci/mac-runner.sh"
drop "$main/scripts/ci/mac-runner.sh.old"
grep -qx "root=$work/shared" "$main/scripts/ci/mac-runner.sh" || fail "\`up\` would touch the real folder"
git -C "$main" add . && git -C "$main" -c user.name=t -c user.email=t@t commit -qm t
git clone -q "$main" "$work/clone"
fake "$work/bin/gh" <<'SH'
#!/bin/bash
echo "gh $*" >>"$FAKE/asked"
[[ ! -e $FAKE/signed-out ]] || exit 4
case $* in
  *"PUT"*fork-pr-contributor-approval*) echo all_external_contributors >"$FAKE/policy" ;;
  *fork-pr-contributor-approval*) cat "$FAKE/policy" ;;
  "variable list"*) cut -d' ' -f1 "$FAKE/variable" 2>/dev/null ;;
  "variable set"*) echo "${!#}" >"$FAKE/variable" ;;
  "variable delete"*) rm "$FAKE/variable" ;;
  *registration-token*) echo TOKEN; echo "7 online idle" >"$FAKE/registered" ;;
  *"DELETE"*/actions/runners/7*) rm "$FAKE/registered" ;;
  *actions/runners\?*) cat "$FAKE/registered" 2>/dev/null ;;
  *git/ref/heads/main*) echo abc ;;
  *actions/runs\?branch=*) echo 5 ;;
  *actions/runs/5/jobs*) cat "$FAKE/proof" ;;
esac
exit 0
SH
fake "$work/bin/ssh" <<'SH'
#!/bin/bash
if [[ $1 == -G ]]; then echo "identityfile $FAKE/key"; exit; fi
line=${!#}
echo "ssh $line" >>"$FAKE/asked"
case $line in
  "id -Gn "*) cat "$FAKE/groups" ;;
  *"machine.sh running "*) exit 1 ;;
  *"machine.sh proven ") [[ -e $FAKE/proven ]] ;;
  *"machine.sh proven yes "*) : >"$FAKE/proven" ;;
  *"machine.sh harmony "*) [[ -e $FAKE/harmony ]] ;;
  *"machine.sh "*) echo working ;;
  *) exec /bin/bash -c "$line" ;;
esac
SH
runner() { PROVE_EVERY=0 bash "$work/clone/scripts/ci/mac-runner.sh" "$@" 2>&1; }
untouched() { [[ ! -e $work/shared && ! -e $work/variable && ! -e $work/registered ]] || fail "$1: $said"; }
echo staff admin >"$work/groups"
echo all_external_contributors >"$work/policy"
said=$(runner up ci@mac) && fail "\`up\` takes an account"
said=$(runner up mac) && fail "it goes up as somebody who administers the Mac"
[[ $said == *"ci administers mac"* ]] || fail "an administrator is refused late: $said"
untouched "it goes up for an administrator"
echo staff >"$work/groups"
echo first_time_contributors >"$work/policy"
said=$(runner up mac <<<n) && fail "it goes up while strangers need no approval"
untouched "it goes up while strangers need no approval"
[[ $(cat "$work/policy") == first_time_contributors ]] || fail "a setting is changed against a no"

mkdir -p "$work/elsewhere/etc/kept"
ln -s "$work/elsewhere" "$work/shared"
said=$(runner up mac <<<y) && fail "it goes up in a folder that is not the runner's"
[[ $said == *"is not ours"* && -e $work/elsewhere/etc/kept ]] || fail "a link in place of the folder is followed: $said"
[[ $(cat "$work/policy") == all_external_contributors ]] || fail "a yes does not change the setting"
drop "$work/shared"

# The first time it must refuse a job before CI hears of it.
echo "completed failure mac true" >"$work/proof"
said=$(runner up mac) && fail "it goes up although a refused job goes on"
drop "$work/shared"
untouched "a Mac that does not refuse stays"
grep -q 'DELETE repos/.*/git/refs/heads/mac-runner-proof-' "$work/asked" || fail "the proof's branch stays"
echo "completed failure mac false" >"$work/proof"
drop "$work/asked"
said=$(runner up mac) || fail "it does not go up: $said"
[[ $(cat "$work/variable") == mac && -e $work/proven ]] || fail "CI is not told: $said"
grep -nE 'machine.sh start|contents/.github|machine.sh proven yes|variable set' "$work/asked" | cut -d: -f2- |
  sed -E 's/.*(start|contents|proven yes|variable set).*/\1/' | xargs | grep -qx 'start contents proven yes variable set' ||
  fail "CI is told before the proof"
said=$(runner up other) && fail "a second Mac goes up beside the first"
: >"$work/signed-out"
drop "$work/asked"
said=$(runner down mac) && fail "\`down\` says off though GitHub was never reached"
[[ $said == *"type \`down mac\` again"* && $said != *"mac is off"* ]] || fail "\`down\` says off though GitHub was never reached: $said"
grep -q 'machine.sh stop' "$work/asked" || fail "the Mac goes on because GitHub was not reached"
said=$(runner unsetup boss@mac <<<y) && fail "unsetup takes silence for \"not up\""
[[ $said == *"could not be asked"* ]] || fail "unsetup takes silence for \"not up\": $said"
drop "$work/signed-out" "$work/asked"
said=$(runner down mac) || fail "it does not go down: $said"
[[ ! -e $work/variable && ! -e $work/registered ]] || fail "\`down\` leaves something on GitHub"
grep -E 'variable delete|machine.sh stop' "$work/asked" | head -1 | grep -q 'variable delete' || fail "runs still choose a Mac that is going down"
drop "$work/asked"
: >"$work/harmony"
said=$(runner up mac) || fail "it does not go up again: $said"
[[ $(cat "$work/variable") == "mac harmony" ]] || fail "CI is not told of the HarmonyOS tools: $said"
grep -q 'contents/' "$work/asked" && fail "the proof is made each time"
said=$(runner down mac)
[[ ! -e $work/variable ]] || fail "\`down\` leaves a Mac with HarmonyOS tools to CI: $said"

# A changed copy of the scripts goes nowhere, the administrator's script above all.
for change in 'new file' 'commit'; do
  if [[ $change == commit ]]; then
    echo >>"$work/clone/scripts/ci/mac-runner/job-started.sh"
    git -C "$work/clone" -c user.name=t -c user.email=t@t commit -qam t
  else
    : >"$work/clone/scripts/ci/mac-runner/new.sh"
  fi
  drop "$work/asked"
  : >"$work/asked"
  for command in 'up mac' 'setup boss@mac' 'unsetup boss@mac'; do
    # shellcheck disable=SC2086
    said=$(runner $command <<<y) && fail "$command with a $change goes to the Mac"
    [[ $said == *"not main's"* ]] || fail "$command with a $change goes to the Mac: $said"
  done
  grep '^ssh' "$work/asked" && fail "a $change reaches the Mac"
  drop "$work/clone/scripts/ci/mac-runner/new.sh"
done

if [[ $(uname -s) != Darwin ]]; then
  echo "mac runner ok, without the sandbox, the supervisor, --purge and setup"
  exit 0
fi

# What `up` says at once instead of leaving it to the first run.
fake "$work/bin/uname" <<'SH'
#!/bin/sh
if [ "$1" = -s ]; then echo Darwin; else echo arm64; fi
SH
fake "$work/bin/xcrun" <<<'#!/bin/sh'
sed -i '' "s|^LOCK_NAME=.*|LOCK_NAME=$work/lock-name|" "$mac/etc/machine.sh"
sed -n 's/^VERSION=//p' "$mac/etc/machine.sh" >"$mac/app/.version"
prepare() { bash "$mac/etc/machine.sh" prepare o/r "$1" 1 2>&1; }
said=$(prepare 0) || fail "it does not go up without a lock: $said"
[[ $said == *"without a build lock"* ]] || fail "nobody is told that there is no lock"
: >"$work/build.lock"
ln "$work/build.lock" "$work/lock-name"
said=$(prepare 0) || fail "a free lock stops it: $said"
[[ $said != *"without a build lock"* ]] || fail "the lock is not seen"
said=$(prepare 999999) && fail "it goes up on a full disk"
lockf -k "$work/build.lock" sleep 30 &
holder=$!
sleep 1
said=$(prepare 0) && fail "it goes up while another build holds the lock"
[[ $said == *"another build on this Mac holds the lock"* ]] || fail "a held lock is not named: $said"
kill "$holder"
wait "$holder" 2>/dev/null || true
drop "$work/lock-name"
ln -s "$work/nowhere" "$work/lock-name"
said=$(prepare 0) && fail "a link in place of the lock passes"
drop "$work/lock-name" "$work/bin/uname" "$work/bin/xcrun"
printf 'REPOSITORY=o/r\nFLOOR_GB=0\nLIMIT_GB=1000\nLOCK=\nJOBS=1\n' >"$mac/etc/settings"

# A change of the rules asks for a new proof.
bash "$mac/etc/machine.sh" proven && fail "a proof is there before one was made"
bash "$mac/etc/machine.sh" proven yes
bash "$mac/etc/machine.sh" proven || fail "the proof is forgotten"
echo >>"$mac/etc/rules.sh"
bash "$mac/etc/machine.sh" proven && fail "changed rules pass for proven"

# One job for each listener, and after each one what the job left. The job is long enough to be seen;
# the first leaves a process that calls itself the Worker, which must not count as a job in hand.
fake "$mac/app/bin/Runner.Listener" <<SH
#!/bin/bash
echo "\$*" >>"$work/order"
if [[ ! -e "$work/left" ]]; then
  (exec -a "$mac/app/bin/Runner.Worker" sleep 60) &
  echo \$! >"$work/left"
fi
(exec -a "$mac/app/bin/Runner.Worker" sleep 2)
SH
fake "$mac/etc/bin/sandbox-exec" <<'SH'
#!/bin/bash
while [[ $1 != */Runner.Listener ]]; do shift; done
exec "$@"
SH
: >"$work/order"
SUPERVISOR_EVERY=1 bash "$mac/etc/supervisor.sh" >/dev/null 2>&1 &
supervisor=$!
for _ in {1..30}; do
  (($(grep -c run "$work/order") < 3)) || break
  sleep 1
done
: >"$mac/state/stop"
wait "$supervisor"
# Without the firewall no listener starts.
runs=$(grep -c run "$work/order")
echo '#!/bin/sh' >"$work/bin/nc"
SUPERVISOR_EVERY=1 bash "$mac/etc/supervisor.sh" >/dev/null 2>&1 &
supervisor=$!
sleep 3
: >"$mac/state/stop"
wait "$supervisor"
(($(grep -c run "$work/order") == runs)) || fail "it takes jobs without the firewall"
drop "$work/bin/nc"
kill "$(cat "$work/left")" || fail "the drill lost its leftover"
[[ $(head -5 "$work/order" | xargs) == "run --once ended run --once ended run --once" && $(tail -1 "$work/order") == ended ]] ||
  fail "leftovers of a job stay: $(xargs <"$work/order")"

# Between two jobs the build lock stays with CI, and not for longer.
printf '#!/bin/sh\nexit 1\n' >"$work/bin/nc"
chmod +x "$work/bin/nc"
: >"$work/build.lock"
sed -i '' "s|^LOCK=.*|LOCK=$work/build.lock|" "$mac/etc/settings"
sed -i '' 's/sleep 2)$/sleep 3)/' "$mac/app/bin/Runner.Listener"
taken() { ! lockf -k -s -t 0 "$work/build.lock" true; }
: >"$work/order"
SUPERVISOR_EVERY=1 SUPERVISOR_LINGER=30 bash "$mac/etc/supervisor.sh" >/dev/null 2>&1 &
supervisor=$!
for _ in {1..40}; do taken && break; sleep 0.5; done
between=''
while (($(grep -c run "$work/order") < 3)); do
  taken || between=free
  sleep 0.2
done
[[ -z $between ]] || fail "another build gets in between two jobs"
: >"$mac/state/stop-now"
wait "$supervisor"
taken && fail "a Mac that is off keeps the lock"
fake "$mac/app/bin/Runner.Listener" <<SH
#!/bin/bash
[[ ! -e "$work/once" ]] || exec sleep 5
: >"$work/once"
(exec -a "$mac/app/bin/Runner.Worker" sleep 3)
SH
SUPERVISOR_EVERY=1 SUPERVISOR_LINGER=3 bash "$mac/etc/supervisor.sh" >/dev/null 2>&1 &
supervisor=$!
for _ in {1..40}; do taken && break; sleep 0.5; done
for _ in {1..40}; do taken || break; sleep 0.5; done
taken && fail "an idle Mac keeps the lock from other builds"
: >"$mac/state/stop-now"
wait "$supervisor"
sed -i '' "s|^LOCK=.*|LOCK=|" "$mac/etc/settings"
drop "$work/bin/nc"

# --purge: all a job can write in the home, macOS's locked folders too, and nobody else's home.
home=$work/purged
mkdir -p "$home"/{.ssh,.cargo,Desktop/x,Library/Caches/x,Library/LaunchAgents,Library/Keychains}
chmod +a "everyone deny delete" "$home/Desktop"
: >"$home/.cargo/config.toml"
mkdir -p "$home/Documents/closed/x"
chmod 000 "$home/Documents"
chflags uchg "$home/.cargo/config.toml"
: >"$work/admin"
below "$home" "$mac"
HOME=$home bash "$mac/etc/machine.sh" purge 2>/dev/null && fail "somebody's home is emptied"
[[ -e $home/.cargo && -e $mac ]] || fail "somebody's home is emptied"
drop "$work/admin"
below "$home" "$mac"
HOME=$home bash "$mac/etc/machine.sh" purge || fail "--purge gives up"
[[ $(cd "$home" && find . -mindepth 1 | sort | xargs) == "./.ssh ./Library ./Library/Keychains" && ! -e $mac ]] ||
  fail "--purge keeps or loses the wrong things"

# What cannot be deleted is named at the end, and the rest is gone all the same. `Desktop` answers
# nobody, as macOS has it over ssh; that alone is no failure.
fake "$work/bin/rm" <<'SH'
#!/bin/sh
case $2 in */Desktop | */stuck) exit 1 ;; esac
exec /bin/rm "$@"
SH
fake "$work/bin/ls" <<'SH'
#!/bin/sh
case $1 in */Desktop) exit 1 ;; esac
exec /bin/ls "$@"
SH
install_mac
mkdir "$home"/{Desktop,later}
below "$home" "$mac"
HOME=$home bash "$mac/etc/machine.sh" purge || fail "a folder of macOS's makes --purge fail"
[[ ! -e $home/later && ! -e $mac ]] || fail "--purge stops at a folder of macOS's"
install_mac
mkdir "$home"/{stuck,later}
below "$home" "$mac"
said=$(HOME=$home bash "$mac/etc/machine.sh" purge 2>&1) && fail "--purge is silent about what it leaves"
[[ $said == *"deleted: $home/stuck. "* && ! -e $home/later && ! -e $mac ]] || fail "--purge stops in the middle: $said"
drop "$work/bin/rm" "$work/bin/ls"

# `setup` and `unsetup`, below a folder of this test and with stand-ins for what changes a Mac. One
# that is missing here would be macOS's own: so only names from this list are allowed.
top=$work/top
stand=$work/stand
mkdir -p "$stand" "$top"/{Library/LaunchDaemons,Users/Shared,Users/boss/ci}
chmod 755 "$top/Users/boss"
: >"$top/Users/boss/ci/build.lock"
mkdir -p "$top/Users/boss/ci/tools"/{bin,sdk/default}
for tool in ohpm hvigorw; do fake "$top/Users/boss/ci/tools/bin/$tool" <<<'#!/bin/sh'; done
: >"$top/Users/boss/ci/tools/sdk/default/sdk-pkg.json"
chmod -R go-rwx "$top/Users/boss/ci/tools"
fake "$stand/any" <<'SH'
#!/bin/bash
me=$(basename "$0")
[[ $me == id || $me == nc ]] || echo "$me $*" >>"$FAKE/admin"
case "$me $*" in
  "id -u") echo 0 ;;
  "id -u ci") [[ -e $FAKE/user ]] && echo 555 ;;
  "dscl . -read /Users/boss "*) echo "NFSHomeDirectory: $FAKE/top/Users/boss" ;;
  "dscl . -read /Users/ci "*) cat "$FAKE/user" ;;
  "dscl . -read /Groups/"*) [[ ! -e $FAKE/everybody ]] ;;
  "dseditgroup -o checkmember -m ci admin") [[ -e $FAKE/ci-is-admin ]] ;;
  "dseditgroup -o checkmember "*) exit 0 ;;
  "sysadminctl -addUser ci -fullName "*) echo "$4" >"$FAKE/user" ;;
  "createhomedir -c -u ci") [[ ! -e $FAKE/broken-off ]] || exit 1; mkdir -p "$FAKE/top/Users/ci" ;;
  "uname -m") echo arm64 ;;
  "sysadminctl -deleteUser ci") [[ ! -e $FAKE/macos-refuses ]] || exit 1; rm -r "$FAKE/user" "$FAKE/top/Users/ci" ;;
  "launchctl print "*) [[ -e $FAKE/loaded ]] ;;
  "launchctl bootstrap "*) : >"$FAKE/loaded" ;;
  "launchctl bootout "*) rm "$FAKE/loaded" ;;
  "sudo -u ci nc "*) [[ ! -e $FAKE/loaded || -e $FAKE/no-effect ]] ;;
  "sudo -H -u ci /bin/bash "*) HOME=$FAKE/top/Users/ci exec "${@:4}" ;;
esac
SH
for tool in chown id dscl dseditgroup sysadminctl createhomedir launchctl pfctl sudo nc ps uname xcrun; do ln -s any "$stand/$tool"; done
sed -e "s|^system=''|system='$top'|" -e "s|^PATH=.*|PATH=$stand:/usr/bin:/bin|" "$scripts/admin.sh" >"$work/admin.sh"
[[ $(grep -c "^system='$top'\|^PATH=$stand:/usr/bin:/bin\$" "$work/admin.sh") == 2 ]] || fail "setup would change this Mac"
as_admin() { SUDO_USER=boss bash "$work/admin.sh" "$1" boss "ssh-ed25519 KEY" "${2-ci/build.lock}" "${3-ci/tools}" 2>&1; }

shared=$top/Users/Shared/lingxia-build.lock
# Broken off after the user was made, then again.
: >"$work/broken-off"
said=$(as_admin setup) && fail "setup goes on without a home for ci"
drop "$work/broken-off"
for round in first second; do
  said=$(as_admin setup) || fail "the $round setup: $said"
  [[ $shared -ef $top/Users/boss/ci/build.lock ]] || fail "the $round setup: the lock has no second name"
  [[ $(stat -f %Lp "$top/Users/boss") == 700 ]] || fail "the $round setup: the administrator's home is open"
  [[ $(cat "$top/Users/ci/.ssh/authorized_keys") == "restrict ssh-ed25519 KEY" ]] || fail "the $round setup: the key is not there once"
  [[ $(cat "$top/Library/LingXiaCIRunner/undo") == "755 $top/Users/boss" ]] || fail "the $round setup: how it was is forgotten"
  tools=$top/Library/LingXiaCIRunner/command-line-tools
  [[ -x $tools/bin/ohpm && $(stat -f %Lp "$tools/bin/ohpm" "$tools/sdk" | xargs) == "755 755" ]] || fail "the $round setup: ci cannot use the HarmonyOS tools"
done
grep -q "^chown -R root:wheel $tools\$" "$work/admin" || fail "a job could change the HarmonyOS tools"
install_mac
sed "s|^HARMONY_TOOLS=.*|HARMONY_TOOLS=$tools|" "$scripts/rules.sh" >"$mac/etc/rules.sh"
bash "$mac/etc/machine.sh" harmony || fail "the HarmonyOS tools are not seen"
chmod 000 "$tools/bin/ohpm"
bash "$mac/etc/machine.sh" harmony && fail "HarmonyOS tools that ci cannot start pass"
chmod 755 "$tools/bin/ohpm"
said=$(as_admin setup ci/build.lock ci) && fail "a folder without the HarmonyOS tools passes"
[[ -x $tools/bin/ohpm ]] || fail "a wrong folder costs the tools that are there"
said=$(as_admin setup ci/build.lock '') || fail "setup without --harmony: $said"
[[ -x $tools/bin/ohpm ]] || fail "setup without --harmony takes the tools away"
[[ $(grep -c addUser "$work/admin") == 1 ]] || fail "the user is made twice"
plutil -lint "$top/Library/LaunchDaemons/"*.plist >/dev/null || fail "launchd cannot read the firewall's file"
/sbin/pfctl -n -f "$top/Library/LingXiaCIRunner/firewall.conf" 2>/dev/null || fail "the firewall rule does not parse"
grep -q "user 555" "$top/Library/LingXiaCIRunner/firewall.conf" || fail "the firewall rule is for somebody else"

# A link where the lock's second name belongs is replaced, not followed.
mkdir "$top/Users/boss/private"
for target in "$top/Users/boss/private" "$top/Users/boss/ci/build.lock"; do
  drop "$shared"
  ln -s "$target" "$shared"
  said=$(as_admin setup) || fail "setup with a link in place of the lock: $said"
  [[ ! -L $shared && $shared -ef $top/Users/boss/ci/build.lock && -z $(ls "$top/Users/boss/private") ]] || fail "a link in place of the lock is followed"
done
drop "$shared" "$top/Users/boss/private"
mkdir "$shared"
said=$(as_admin setup) && fail "a folder in place of the lock passes"
drop "$shared"

# macOS does not let the user go: say what helps, and keep the firewall.
: >"$work/macos-refuses"
said=$(as_admin unsetup) && fail "unsetup passes though the user is still there"
[[ $said == *"full disk access"* && -e $work/loaded ]] || fail "unsetup stops without a word of help: $said"
drop "$work/macos-refuses" "$work/admin"
: >"$work/admin"
said=$(as_admin unsetup) || fail "unsetup: $said"
[[ $(stat -f %Lp "$top/Users/boss") == 755 && -e $top/Users/boss/ci/build.lock ]] || fail "the administrator's home is not as it was"
[[ $(cd "$top" && find . -type f -o -name ci -o -name 'LingXia*' | sort | xargs) == "./Users/boss/ci ./Users/boss/ci/build.lock ./Users/boss/ci/tools/bin/hvigorw ./Users/boss/ci/tools/bin/ohpm ./Users/boss/ci/tools/sdk/default/sdk-pkg.json" ]] || fail "unsetup leaves something: $(find "$top")"
[[ $said == *"left: macOS's packet filter"* ]] || fail "unsetup does not say what it leaves"
as_admin unsetup >/dev/null || fail "a second unsetup fails"
mkdir "$top/Library/LingXiaCIRunner"
: >"$top/Library/LingXiaCIRunner/undo"
said=$(as_admin unsetup) || fail "unsetup stops at an empty note: $said"
[[ ! -e $top/Library/LingXiaCIRunner ]] || fail "unsetup stops at an empty note"

: >"$work/everybody"
drop "$work/admin"
as_admin setup '' >/dev/null || fail "setup without a lock fails"
grep -q 'dseditgroup -o edit' "$work/admin" && fail "a Mac that lets everybody in by ssh is limited to some"
: >"$work/no-effect"
said=$(as_admin setup) && fail "a firewall rule without effect passes"
drop "$work/no-effect"
: >"$work/ci-is-admin"
said=$(as_admin setup) && fail "an administrator named ci passes"
said=$(as_admin unsetup) && fail "an administrator named ci is deleted"
drop "$work/ci-is-admin"
echo "Somebody" >"$work/user"
said=$(as_admin unsetup) && fail "somebody's user ci is deleted"
[[ -e $work/user ]] || fail "somebody's user ci is deleted"

# --print changes nothing and asks nobody.
drop "$work/admin" "$work/asked"
echo "ssh-ed25519 KEY me@here" >"$work/key.pub"
for command in setup unsetup; do
  said=$(PATH="$stand:$PATH" bash "$scripts.sh" "$command" boss@mac --lock ci/build.lock --harmony ci/tools --print 2>&1) || fail "$command --print: $said"
  [[ ! -e $work/admin && ! -e $work/asked ]] || fail "$command --print does something"
done

# The sandbox. Nothing is sent: 192.0.2.0/24 belongs to nobody, and what is refused is refused here.
boxed() {
  /usr/bin/sandbox-exec -D ROOT="$work/box" -D HOMES=/Users -D OWN_HOME="$work/box/own" \
    -D OWN_TEMP="$(cd "$work" && pwd -P)" -f "$scripts/sandbox.sb" "$@"
}
cat >"$work/try.c" <<'C'
#include <arpa/inet.h>
#include <bootstrap.h>
#include <errno.h>
#include <fcntl.h>
#include <mach/mach.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
/* try mach NAME | tcp ADDRESS PORT | udp ADDRESS PORT | bind ADDRESS PORT: "refused" when the sandbox says no. */
int main(int argc, char **argv) {
  if (!strcmp(argv[1], "mach")) {
    mach_port_t port;
    puts(bootstrap_look_up(bootstrap_port, argv[2], &port) == BOOTSTRAP_NOT_PRIVILEGED ? "refused" : "open");
    return 0;
  }
  int six = strchr(argv[2], ':') != NULL, port = htons(atoi(argv[3]));
  struct sockaddr_in a4 = {.sin_family = AF_INET, .sin_port = port};
  struct sockaddr_in6 a6 = {.sin6_family = AF_INET6, .sin6_port = port};
  if (inet_pton(six ? AF_INET6 : AF_INET, argv[2], six ? (void *)&a6.sin6_addr : (void *)&a4.sin_addr) != 1) return 2;
  int s = socket(six ? AF_INET6 : AF_INET, strcmp(argv[1], "udp") ? SOCK_STREAM : SOCK_DGRAM, 0);
  fcntl(s, F_SETFL, O_NONBLOCK);
  int r = (strcmp(argv[1], "bind") ? connect : bind)(s, six ? (void *)&a6 : (void *)&a4, six ? sizeof a6 : sizeof a4);
  puts(r && errno == EPERM ? "refused" : "open");
  return 0;
}
C
cc -o "$work/try" "$work/try.c"
sandbox() { # refused|open KIND WHAT...
  local got
  got=$(boxed "$work/try" "${@:2}")
  [[ $got == "$1" ]] || fail "the sandbox: ${*:2} is '$got', not $1"
}
for port in 22 443 5037; do
  for address in 127.0.0.1 ::1 ::ffff:127.0.0.1; do
    [[ $address:$port == ::ffff:127.0.0.1:443 ]] || sandbox refused tcp "$address" "$port"
  done
done
for port in 22 80 445 5555; do sandbox refused tcp 192.0.2.1 "$port"; done
sandbox refused udp 192.0.2.1 53
sandbox open tcp 192.0.2.1 443
for address in 127.0.0.1 0.0.0.0 ::1 ::; do sandbox refused bind "$address" 5037; done
for service in com.apple.CoreSimulator.CoreSimulatorService com.apple.xpc.smd com.apple.backgroundtaskmanagement \
  com.apple.securityd.xpc; do
  sandbox refused mach "$service"
done
# The runner's TLS needs it; the Mac's keychain stays shut all the same.
sandbox open mach com.apple.SecurityServer
[[ -r /Library/Keychains/System.keychain ]] || fail "no keychain of the Mac to try"
boxed /bin/cat /Library/Keychains/System.keychain >/dev/null 2>&1 && fail "the sandbox: a job reads the Mac's keychain"
sandbox open mach com.apple.system.opendirectoryd.libinfo

echo "mac runner ok"
