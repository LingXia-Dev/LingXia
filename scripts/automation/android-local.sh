#!/usr/bin/env bash
# Drive only the named, already running USB host. Leave its session and install intact.
set -euo pipefail
cd "$(dirname "$0")/../.."
session=${1:?provide the session name}
device=${2:?provide the adb serial}
profile=${3:-smoke}
sha=$(git rev-parse HEAD)
root=$PWD
tests=examples/lingxia-showcase/conformance
mkdir -p "$root/$tests/test-results"
out=$(mktemp -d "$root/$tests/test-results/local.XXXXXXXX")
echo "Local diagnostic evidence: $out"
node scripts/automation/android-local.mjs "$session" "$device" "$sha" "$profile" > "$out/plan.json"
pids=()
ports=()
tmp=$(mktemp -d)
cleanup() {
  for p in ${ports[@]+"${ports[@]}"}; do adb -s "$device" reverse --remove "tcp:$p" || true; done
  for pid in ${pids[@]+"${pids[@]}"}; do kill "$pid" 2>/dev/null || true; done
  rm -rf "$tmp"
}
trap cleanup EXIT
fixture() {
  local name=$1 port pid
  shift
  : > "$tmp/url-$name"
  node "$tests/tests/harness/$name-fixture.mjs" --port 0 "$@" > "$tmp/url-$name" &
  pid=$!
  pids+=("$pid")
  for ((i=0; i<100; i++)); do
    if read -r url < "$tmp/url-$name" 2>/dev/null; then
      port=${url##*:}
      port=${port%%/*}
      adb -s "$device" reverse --no-rebind "tcp:$port" "tcp:$port"
      ports+=("$port")
      return
    fi
    kill -0 "$pid"
    sleep 0.1
  done
  echo "Fixture startup timed out" >&2
  exit 1
}
args=()
if [[ "$profile" != full && "$profile" != compat ]]; then
  while read -r id; do args+=(--id "$id"); done < <(node -p 'require(process.argv[1]).selected.join("\n")' "$out/plan.json")
  (( ${#args[@]} > 0 )) || exit 2
fi
while read -r tag; do
  if [[ -n "$tag" ]]; then args+=(--tag "$tag"); fi
done < <(node -p 'require(process.argv[1]).tags.join("\n")' "$out/plan.json")
digest=$(node -p 'require(process.argv[1]).installedHost.apkSha256' "$out/plan.json")
fixture http
args+=(--arg "httpBase=$url")
if [[ "$profile" == native || "$profile" == compat || "$profile" == full ]]; then
  fixture android-device --device "$device"
  args+=(--secret-arg "androidDevice=$url")
fi
status=0
(cd "$tests" && lxdev --session "$session" test --preset android \
  --arg "showcaseSha=$sha" --arg "apkSha256=$digest" "${args[@]}" --output-dir "$out/android") || status=$?
suites=()
if [[ "$profile" == full ]]; then
  feature=failure logic=failure
  node "$tests/tests/feature-coverage.mjs" --report "$out/android/report.json" >"$out/features.log" 2>&1 && feature=success
  node "$tests/tests/scripts/check-covers.mjs" "$out/android/report.json" >"$out/logic.log" 2>&1 && logic=success
  suites+=(--suite "featureCoverage=$feature" --suite "logicCoverage=$logic")
fi
if [[ "$profile" == perf || "$profile" == full ]]; then
  node scripts/automation/device-perf.mjs "$out/android" >"$out/performance.json" || status=1
fi
if ((status != 0)); then suites+=(--suite runner=failure); else suites+=(--suite runner=success); fi
quality=scripts/automation/showcase-quality.mjs
node "$quality" collect --platform android --reports "$out" --dir "$out/records"
node "$quality" summary --gate "${suites[@]}" --plan "$out/plan.json" --dir "$out/records" --json "$out/summary.json" --matrix "$out/matrix"
exit "$status"
