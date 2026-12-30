#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
session=${1:?provide the session name}
device=${2:?provide the USB serial}
profile=${3:-smoke}
tests=examples/lingxia-showcase/conformance
mkdir -p "$tests/test-results"
out=$(mktemp -d "$PWD/$tests/test-results/local.XXXXXXXX")
echo "Local diagnostic evidence: $out"
tool=scripts/automation/harmony-local.mjs
node "$tool" plan "$out" "$session" "$device" "$profile" > "$out/selection"
args=()
while read -r id; do args+=(--id "$id"); done < "$out/selection"
[[ "$profile" == full || ${#args[@]} -gt 0 ]] || exit 2
tmp=$(mktemp -d)
ports=()
pids=()
routes() { hdc -t "$device" fport ls; }
owns() {
  routes | tr -d '\r' | awk -v d="$device" -v p="tcp:$1" '$1==d && $2==p && $3==p && $4=="[Reverse]" {found++} END {exit found!=1}'
}
# Invoked by the EXIT trap.
# shellcheck disable=SC2329
cleanup() {
  local rc=$?
  trap - EXIT
  for pid in ${pids[@]+"${pids[@]}"}; do kill "$pid" 2>/dev/null || true; done
  for port in ${ports[@]+"${ports[@]}"}; do
    if owns "$port"; then
      hdc -t "$device" fport rm "tcp:$port" "tcp:$port" || rc=1
      if owns "$port"; then rc=1; fi
    else
      rc=1
    fi
  done
  for pid in ${pids[@]+"${pids[@]}"}; do wait "$pid" || rc=1; done
  rm -rf "$tmp"
  printf '%s\n' "$rc" > "$out/exit-code"
  exit "$rc"
}
trap cleanup EXIT
fixture() {
  local name=$1 port pid url rules
  shift
  node "$tests/tests/harness/$name-fixture.mjs" --port 0 "$@" > "$tmp/$name" &
  pid=$!
  pids+=("$pid")
  for ((i=0;i<120;i++)); do
    if [[ -s "$tmp/$name" ]] && read -r url < "$tmp/$name"; then
      [[ "$url" =~ ^http://127\.0\.0\.1:([0-9]+)(/[^[:space:]]+)?$ ]] || exit 2
      port=${BASH_REMATCH[1]}
      rules=$(routes)
      if grep -Eq "(^|[[:space:]])tcp:$port([[:space:]]|$)" <<< "$rules"; then
        echo 'Fixture port already forwarded' >&2
        exit 2
      fi
      hdc -t "$device" rport "tcp:$port" "tcp:$port"
      ports+=("$port")
      owns "$port" || exit 2
      if [[ "$name" == http ]]; then args+=(--arg "httpBase=$url")
      else args+=(--secret-arg "harmonyDevice=$url"); fi
      return
    fi
    kill -0 "$pid"
    sleep .1
  done
  exit 2
}
fixture http
if [[ "$profile" == full || "$profile" == native || "$profile" == graphics || "$profile" == smoke ]]; then
  fixture harmony-device --device "$device"
fi
if [[ "$profile" == full && -n "${LX_ORIENTATION_DEVICE:-}" ]]; then
  args+=(--secret-arg "orientationDevice=$LX_ORIENTATION_DEVICE")
fi
sha=$(node -p 'require(process.argv[1]).sha' "$out/plan.json")
status=0
(cd "$tests" && lxdev --session "$session" test --preset harmony --arg "showcaseSha=$sha" \
  "${args[@]}" --output-dir "$out/harmony") || status=$?
if [[ "$profile" == full ]]; then
  node "$tests/tests/feature-coverage.mjs" --report "$out/harmony/report.json" >"$out/features.log" 2>&1 || status=1
  node "$tests/tests/scripts/check-covers.mjs" "$out/harmony/report.json" >"$out/logic.log" 2>&1 || status=1
fi
node "$tool" verify "$out" "$session" "$device" "$status"
exit "$status"
