#!/usr/bin/env bash
# When ci-continue.sh repeats the lost jobs of a CI run and when not, against a fake GitHub.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
fail() { echo "ci-continue case failed: $*" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
unset DRY_RUN GITHUB_STEP_SUMMARY
export FAKE=$work PATH="$work/bin:$PATH"
mkdir "$work/bin"
cat >"$work/bin/gh" <<'SH'
#!/usr/bin/env bash
jq_of() { while (($#)); do if [[ $1 == --jq ]]; then echo "$2"; return; fi; shift; done; echo .; }
answer() { [[ -e $FAKE/$1 ]] || exit 1; jq -r "$(jq_of "${args[@]}")" "$FAKE/$1"; }
# A push that comes in between: the first line of `happens` is a file, the second its new content.
moves() { [[ ! -s $FAKE/happens ]] || { tail -n +2 "$FAKE/happens" >"$FAKE/$(head -1 "$FAKE/happens")"; rm "$FAKE/happens"; }; }
args=("$@")
case " $* " in
  *"-X POST"*/rerun-failed-jobs*)
    [[ ! -e $FAKE/refuses ]] || { mv "$FAKE/refuses" "$FAKE/happens"; moves; exit 1; }
    echo "$*" >>"$FAKE/repeated" ;;
  *"/actions/runs/7/jobs"*)
    answer jobs
    [[ " $* " != *" --paginate "* || ! -e $FAKE/jobs-2 ]] || answer jobs-2 ;;
  *"/actions/runs/7 "*) answer run ;;
  *"/check-runs/"*) all=$*; id=${all#*check-runs/}; 
    [[ ! -e $FAKE/silent ]] || { rm "$FAKE/silent"; exit 1; }
    moves
    answer "notes-${id%%/*}" ;;
  *"/pulls "*"head=o:topic"*) answer pulls ;;
  *"/git/ref/heads/"*) answer ref ;;
  *"/workflows/ci.yml/runs "*) answer runs ;;
  *) echo "asked for something else: $*" >&2; exit 2 ;;
esac
SH
printf '#!/bin/sh\n' >"$work/bin/sleep"
chmod +x "$work/bin/"*

run() { # CONCLUSION ATTEMPT [EVENT [BRANCH]]
  jq -n --arg c "$1" --argjson a "$2" --arg e "${3:-pull_request}" --arg b "${4:-topic}" '{status: "completed", conclusion: $c, run_attempt: $a,
    head_sha: "abc", head_branch: $b, event: $e, head_repository: {owner: {login: "o"}}}' >"$work/run"
}
jobs() { # [NAME CONCLUSION NOTE [ours:STEP...]]..., the conclusions of its steps if our Mac had it
  local all='[]' id=0 label steps
  rm -f "$work/jobs-2"
  while (($#)); do
    id=$((id + 1)) label=macos-latest steps=$2
    [[ ${4:-} != ours:* ]] || { label=lingxia-mac steps=${4#ours:}; }
    all=$(jq -c --argjson id "$id" --arg n "$1" --arg c "$2" --arg l "$label" --arg s "$steps" '. + [{id: $id, name: $n, conclusion: $c,
      labels: [$l], steps: ($s | split(",") | map({conclusion: (if . == "null" then null else . end)}))}]' <<<"$all")
    jq -n --arg m "$3" '[{message: $m}]' >"$work/notes-$id"
    [[ ${4:-} != ours:* ]] || shift
    shift 3
  done
  jq -n --argjson all "$all" '{jobs: $all}' >"$work/jobs"
}
repeats() { # yes|no, a part of what it says
  rm -f "$work/repeated"
  local said got=no
  said=$(RUN_ID=7 GITHUB_REPOSITORY=o/r bash "$here/ci-continue.sh" 2>&1) || fail "it breaks: $said"
  [[ ! -e $work/repeated ]] || got=yes
  [[ $got == "$1" && $said == *"$2"* ]] || fail "wanted $1, '$2'; got $got: $said"
}
dropped='The job was not acquired by Runner of type hosted even after multiple attempts'
hand='The run was canceled by @somebody.'
gone='Our Mac did not take: Clippy. This run is cancelled'
pushed='Canceling since a higher priority waiting request exists'
echo '[{"head":{"sha":"abc"}}]' >"$work/pulls"
echo '{"object":{"sha":"abc"}}' >"$work/ref"
echo '{"workflow_runs":[{"id":7}]}' >"$work/runs"

run failure 1
jobs Clippy cancelled "$dropped" Check success '' 'CI Success' failure 'exit 1' example-ios skipped ''
repeats yes 'no machine for: Clippy'
: >"$work/refuses" && repeats yes 'repeat 1 of 2'
run failure 2 && repeats yes 'repeat 2 of 2'
run failure 3 && repeats no 'it had its 2 repeats'
run failure 8 push main && repeats yes 'repeat 8 of 8'
run failure 9 push main && repeats no 'it had its 8 repeats'
run failure 3 workflow_dispatch release/v1.0.0 && repeats yes 'repeat 3 of 8'
run success 1 && repeats no 'it is green'
run failure 1 push && repeats yes 'no machine for: Clippy'
run failure 1 merge_group && repeats no 'starts again by itself'
run failure 1

# Really red, with or without a lost job beside it.
jobs Clippy cancelled "$dropped" Check failure 'exit 1' && repeats no 'really red: Check'
jobs Clippy cancelled "$dropped" Check timed_out '' && repeats no 'really red: Check'
jobs 'CI Success' failure 'exit 1' && repeats no 'no job was lost'
jobs Clippy cancelled "$dropped" example-ios cancelled 'The job has exceeded the maximum execution time of 75m0s' && repeats no 'out of time: example-ios'
jobs Clippy cancelled "$dropped" && : >"$work/silent" && repeats yes 'no machine for: Clippy'
rm "$work/notes-1" && repeats no 'does not say why Clippy ended'
jobs Clippy abandoned "$dropped" && repeats yes 'no machine for: Clippy'
# The second page of a run with many jobs.
jobs Clippy cancelled "$dropped" Check failure 'exit 1'
jq '{jobs: .jobs[1:]}' "$work/jobs" >"$work/jobs-2"
jq '{jobs: .jobs[:1]}' "$work/jobs" >"$work/first" && mv "$work/first" "$work/jobs"
repeats no 'really red: Check'

# Our Mac went away under a job, or its hook refused it: GitHub calls that a failure.
silence='The self-hosted runner lost communication with the server.'
jobs Clippy failure '' ours:success,null,null && repeats yes 'went away or refused: Clippy'
jobs Clippy failure "$silence" ours:success,failure && repeats yes 'went away or refused: Clippy'
jobs Clippy failure 'exit 1' ours:success,failure && repeats no 'really red: Clippy'
jobs Clippy cancelled 'The job has exceeded the maximum execution time of 40m0s' ours:success,cancelled && repeats no 'out of time: Clippy'
jobs Clippy failure '' ours:success,null Check failure 'exit 1' && repeats no 'really red: Check'
jobs Clippy failure "$silence" && repeats no 'really red: Clippy' # a machine of GitHub's

# `Test` gates nothing: it holds up no repeat and is no reason for one, unless it got no machine.
late='The job has exceeded the maximum execution time of 60m0s'
jobs Test failure 'exit 1' Clippy cancelled "$dropped" && repeats yes 'no machine for: Clippy'
jobs Test cancelled "$late" Clippy cancelled "$dropped" && repeats yes 'no machine for: Clippy'
jobs Test failure 'exit 1' && repeats no 'no job was lost'
jobs Test cancelled "$dropped" && repeats yes 'no machine for: Test'

# Cancelled: by a person, by the next push, or by the watch of our Mac.
jobs Clippy cancelled "$hand" && repeats no 'cancelled by hand'
jobs Test cancelled "$dropped" Clippy cancelled "$hand" && repeats no 'cancelled by hand'
run cancelled 1
jobs Test cancelled "$dropped" Clippy cancelled "$hand" && repeats no 'cancelled by hand'
jobs Clippy cancelled "$pushed" && repeats no 'a newer run'
for ended in failure cancelled; do
  jobs 'Our Mac: rust-clippy ' "$ended" "$gone" Clippy cancelled "$hand" && repeats yes 'did not take its jobs'
done
jobs 'Our Mac: rust-clippy ' cancelled "$hand" Clippy cancelled "$hand" && repeats no 'cancelled by hand'
jobs 'Our Mac: rust-clippy ' failure "$gone" Check failure 'exit 1' && repeats no 'really red: Check'

# Only the newest.
run failure 1
jobs Clippy cancelled "$dropped"
# A push while the script reads, and one while GitHub refuses the first request.
for moment in happens refuses; do
  printf '%s\n' pulls '[{"head":{"sha":"def"}}]' >"$work/$moment" && repeats no 'a newer commit is there'
  echo '[{"head":{"sha":"abc"}}]' >"$work/pulls"
  printf '%s\n' runs '{"workflow_runs":[{"id":8}]}' >"$work/$moment" && repeats no 'a newer run is there'
  echo '{"workflow_runs":[{"id":7}]}' >"$work/runs"
done
echo '{"workflow_runs":[{"id":8}]}' >"$work/runs" && repeats no 'a newer run is there'
echo '{"workflow_runs":[{"id":7}]}' >"$work/runs"
echo '[{"head":{"sha":"def"}}]' >"$work/pulls" && repeats no 'a newer commit is there'
echo '[]' >"$work/pulls" && repeats no 'its pull request is closed'
run failure 1 workflow_dispatch
echo '{"object":{"sha":"def"}}' >"$work/ref" && repeats no 'a newer commit is there'
rm "$work/ref" && repeats no 'its branch is gone'

# It writes, so nothing of a pull request gets near it.
ruby -ryaml - "$here/../../.github/workflows/ci-continue.yml" "$here/../../.github/workflows/ci.yml" <<'RUBY' || fail "ci-continue.yml"
flow, ci = ARGV.map { |file| YAML.load_file(file) }
bad = []
on = flow[true] || flow['on']
bad << 'it does not follow CI' unless on == { 'workflow_run' => { 'workflows' => [ci['name']], 'types' => ['completed'] } }
bad << 'every job gets rights' unless flow['permissions'] == {}
bad << '`Test` gates CI, or is called something else' unless ci['jobs']['rust-test']['name'] == 'Test' && !ci['jobs']['ci-success']['needs'].include?('rust-test')
job = flow['jobs'].fetch('continue')
checkout, script = job['steps']
bad << 'it does more than fetch and decide' unless flow['jobs'].size == 1 && job['steps'].size == 2 && script['run'] == 'bash scripts/ci/ci-continue.sh'
bad << 'the action can move' unless checkout['uses'] =~ /\Aactions\/checkout@\h{40}\z/
bad << 'it fetches something else than main' unless checkout['with'] == { 'ref' => '${{ github.event.repository.default_branch }}', 'persist-credentials' => false }
bad << 'it runs on a machine of ours' unless job['runs-on'] == 'ubuntu-latest'
abort bad.join("\n") unless bad.empty?
RUBY
echo "ci-continue ok"
