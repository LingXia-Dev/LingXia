#!/usr/bin/env bash
# Run the showcase's full suite on one attached device from a clean export
# of a commit, and keep every result under an evidence directory, so a
# readiness round always carries the whole suite rather than chosen rows.
#
#   scripts/automation/device-readiness.sh --platform android --device SERIAL
#   scripts/automation/device-readiness.sh --platform macos [--rev REV] [--keep-export]
#     [--dev-smoke]                  (also a dev-build subset of the suite)
#
# Suites run on optimized development hosts; --dev-smoke adds the specs
# that guard dev-session behaviour on a debug build in the same round.
#
# Writes reports and summary.json under <evidence>/<sha>/<platform>/<attempt>/. Exits non-zero when a suite fails or its
# feature or Logic API coverage check does.
set -euo pipefail

platform="" device="" rev="HEAD" keep=0 apps="lingxia-showcase" dev_smoke=0
# Edits and dialogs in a dev build: what developers see in every dev session.
DEV_SMOKE='select below the fold|view lab editors take text|the controls take|a guarded page asks|UI-FEEDBACK-001|PULL-002' 
evidence="${LINGXIA_EVIDENCE_DIR:-$HOME/.cache/lingxia-gpu-evidence/quality/readiness}"
while (( $# )); do
  case "$1" in
    --platform) platform=$2; shift 2 ;;
    --device) device=$2; shift 2 ;;
    --rev) rev=$2; shift 2 ;;
    --evidence) evidence=$2; shift 2 ;;
    --keep-export) keep=1; shift ;;
    --dev-smoke) dev_smoke=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$platform" in
  android|macos|ios|harmony) ;;
  *) echo "--platform android|macos|ios|harmony is required" >&2; exit 2 ;;
esac
[[ "$platform" != macos && -z "$device" ]] && { echo "--device SERIAL is required" >&2; exit 2; }

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
android_target=null
if [[ "$platform" == android ]]; then
  android_target=$(node "$repo/scripts/automation/android-target.mjs" "$device")
fi
sha=$(git -C "$repo" rev-parse --verify "$rev^{commit}")
short=$(git -C "$repo" rev-parse --short "$sha")
out="$evidence/$sha/$platform/$(date -u +%Y%m%dT%H%M%SZ)-$$"
# Exports live beside other agents' as build-src/<rev>-<owner>; each round
# removes only its own.
export_dir="${LINGXIA_EXPORT_ROOT:-$HOME/.cache/lingxia-gpu-evidence/build-src}/$short-${LINGXIA_EXPORT_OWNER:-readiness}-$$"
mkdir -p "$out"
export LINGXIA_RUNNER_INSTANCE="${LINGXIA_RUNNER_INSTANCE:-readiness}"

echo "Exporting $short to $export_dir"
rm -rf "$export_dir"; mkdir -p "$export_dir"
git -C "$repo" archive "$short" | tar -x -C "$export_dir"
# Path dependencies outside the checkout (../fontique, ../../../../rong) resolve
# beside the export as they do beside the checkout.
for sibling in "$(dirname "$repo")"/*; do
  name=$(basename "$sibling")
  if grep -q "\.\./$name\"" "$repo/Cargo.toml" "$repo"/examples/*/native/Cargo.toml 2>/dev/null; then
    ln -sfn "$sibling" "$(dirname "$export_dir")/$name"
  fi
done

# The round's own target directory, removed with the export: nothing another
# build leaves behind reaches it, and its disk comes back after the round.
export CARGO_TARGET_DIR="$export_dir/target"
target="$CARGO_TARGET_DIR"
# The CLI embeds the bridge from packages/, so it installs first.
(cd "$export_dir/packages" && npm install --no-audit --no-fund >/dev/null)
(cd "$export_dir" && cargo build -p lingxia-cli -p lingxia-devtools-cli)
# Copied out at once: the target directory is shared, and another build may
# replace its binaries while this round runs.
mkdir -p "$export_dir/.bin"
cp "$target/debug/lingxia" "$target/debug/lxdev" "$export_dir/.bin/"
lingxia="$export_dir/.bin/lingxia"
lxdev="$export_dir/.bin/lxdev"
(cd "$export_dir" && "$lingxia" gen i18n >/dev/null)
# Generated SDK resources are not committed.
(cd "$export_dir" && "$lingxia" gen icons --input design/icons/svg \
  --android-out lingxia-sdk/android/lingxia/src/main/res/drawable >/dev/null)
(cd "$export_dir" && "$lingxia" gen icons --input design/icons/svg \
  --ios-out lingxia-sdk/apple/Sources/Resources/icons >/dev/null)
# Packages an lxapp imports by their dist (page-runtime, react, test, …).
(cd "$export_dir/packages" && npm run build --workspaces --if-present >/dev/null)

# Every package an lxapp or the workspace resolves must be the export's own:
# a link back into a checkout would bundle its uncommitted code.
check_purity() {
  local root
  root=$(cd "$export_dir" && pwd -P)
  local link resolved bad=0
  while IFS= read -r link; do
    resolved=$(python3 -c 'import os, sys; print(os.path.realpath(sys.argv[1]))' "$link")
    case "$resolved" in
      "$root"/*) ;;
      *) echo "node_modules link $link resolves outside the export: $resolved" >&2; bad=1 ;;
    esac
  done < <(find "$export_dir/packages/node_modules" "$export_dir"/examples/*/lxapp/node_modules "$export_dir"/examples/*/conformance/node_modules -maxdepth 2 -type l 2>/dev/null)
  (( bad == 0 )) || { echo "the export is not self-contained" >&2; exit 1; }
}

wake() {
  [[ "$platform" == android ]] || return 0
  adb -s "$device" shell input keyevent KEYCODE_WAKEUP
  adb -s "$device" shell wm dismiss-keyguard
  adb -s "$device" shell svc power stayon true
  # A permission prompt left by an earlier session sits above any app we
  # launch, so the app never reaches its dev session.
  if adb -s "$device" shell dumpsys activity activities | grep mResumedActivity | grep -q permissioncontroller; then
    echo "dismissing a leftover permission prompt" >&2
    adb -s "$device" shell input keyevent KEYCODE_BACK
  fi
}

# The keyguard can come back mid-run even with stayon set. While a suite
# runs, a watchdog wakes and unlocks the phone within 3 s and records which
# case was running, so no failure is mistaken for a product defect.
anr_count() {
  adb -s "$device" shell dumpsys dropbox data_app_anr 2>/dev/null | grep -c ' data_app_anr ' || true
}

# The same watchdog notes each new ANR record (an "isn't responding" dialog
# holds focus and fails whatever runs under it) with the case it hit.
keyguard_watch() {
  local runner=$1 events=$2 log=$3 anrs=$4
  local seen
  seen=$(anr_count)
  while kill -0 "$runner" 2>/dev/null; do
    local now
    now=$(anr_count)
    if (( now > seen )); then
      local hit
      hit=$(grep '"case_started"' "$events" 2>/dev/null | tail -1 | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
      printf '{"at":"%s","case":"%s"}\n' "$(date -u +%FT%TZ)" "$hit" >>"$anrs"
      seen=$now
    fi
    local window power
    window=$(adb -s "$device" shell dumpsys window 2>/dev/null | grep -c 'isKeyguardShowing=true' || true)
    power=$(adb -s "$device" shell dumpsys power 2>/dev/null | grep -c 'mWakefulness=Asleep' || true)
    if (( window > 0 || power > 0 )); then
      local current
      current=$(grep '"case_started"' "$events" 2>/dev/null | tail -1 | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
      printf '{"at":"%s","case":"%s"}\n' "$(date -u +%FT%TZ)" "$current" >>"$log"
      wake
    fi
    sleep 3
  done
}

(cd "$export_dir/examples/lingxia-showcase/lxapp" && npm install --no-audit --no-fund >/dev/null)
(cd "$export_dir/examples/lingxia-showcase/conformance" && npm install --no-audit --no-fund >/dev/null)
check_purity

# Host-side device control for specs that turn the phone or read its native
# view tree: a capability URL reached from the phone through adb reverse.
fixture_args=()
fixture_pid=""
http_pid=""
reverse_ports=()
restore_setting() {
  local group=$1 key=$2 value=$3
  if [[ "$value" == null ]]; then
    adb -s "$device" shell settings delete "$group" "$key"
  else
    adb -s "$device" shell settings put "$group" "$key" "$value"
  fi
}
cleanup_fixture() {
  local rc=$? port
  trap - EXIT
  if [[ -n "${fixture_log:-}" ]]; then rm -f "$fixture_log"; fi
  [[ -z "$fixture_pid" ]] || kill "$fixture_pid" 2>/dev/null || true
  [[ -z "$http_pid" ]] || kill "$http_pid" 2>/dev/null || true
  if [[ -n "$fixture_pid" ]]; then wait "$fixture_pid" || rc=1; fi
  for port in ${reverse_ports[@]+"${reverse_ports[@]}"}; do
    adb -s "$device" reverse --remove "tcp:$port" || rc=1
  done
  if [[ "$platform" == android && -n "${stay_awake:-}" ]]; then
    restore_setting system user_rotation "$rotation" || rc=1
    restore_setting system accelerometer_rotation "$rotate" || rc=1
    restore_setting global stay_on_while_plugged_in "$stay_awake" || rc=1
  fi
  printf '%s\n' "$rc" > "$out/exit-code"
  exit "$rc"
}
trap cleanup_fixture EXIT
read_setting() {
  local value
  value=$(adb -s "$device" shell settings get "$1" "$2" | tr -d '\r')
  [[ $value =~ ^(null|[0-9]+)$ ]] || return 1
  echo "$value"
}
reverse_port() {
  adb -s "$device" reverse --no-rebind "tcp:$1" "tcp:$1"
  reverse_ports+=("$1")
}
fixture_url() {
  local pid=$1 file=$2
  for _ in $(seq 1 100); do
    kill -0 "$pid" 2>/dev/null || return 1
    if grep -Em1 '^http://127\.0\.0\.1:[0-9]+(/[^ ]*)?$' "$file"; then return; fi
    sleep 0.1
  done
  echo "Fixture startup timed out" >&2
  return 1
}
if [[ "$platform" == android || "$platform" == macos ]]; then
  node "$export_dir/examples/lingxia-showcase/conformance/tests/harness/http-fixture.mjs" --port 0 > "$out/http-base" &
  http_pid=$!
  base=$(fixture_url "$http_pid" "$out/http-base")
  base=${base%/}
  port=${base##*:}
  if [[ "$platform" == android ]]; then reverse_port "${port%%/*}"; fi
else
  base=${LX_DEVICE_HTTP_BASE:?provide the test HTTP fixture URL reachable from the device}
fi
fixture_args+=(--arg "httpBase=$base")
if [[ "$platform" == ios || "$platform" == harmony ]]; then
  fixture_args+=(--secret-arg "orientationDevice=${LX_ORIENTATION_DEVICE:?provide the orientation fixture URL}")
fi
if [[ "$platform" == ios ]]; then
  fixture_args+=(--secret-arg "iosDevice=${LX_IOS_DEVICE:-$LX_ORIENTATION_DEVICE}")
fi
if [[ "$platform" == harmony ]]; then
  fixture_args+=(--secret-arg "harmonyDevice=${LX_HARMONY_DEVICE:?provide the Harmony fixture URL}")
fi
if [[ "$platform" == android ]]; then
  package=$(node -p 'require(process.argv[1]).apps.showcase.package' "$export_dir/lingxia-sdk/android/tests/gpu/probe-targets.json")
  installed=$(adb -s "$device" shell pm list packages "$package" | tr -d '\r')
  if grep -Fxq "package:$package" <<<"$installed"; then
    echo "Use a clean test device. Refusing to replace an installed $package." >&2
    exit 1
  fi
  rotation=$(read_setting system user_rotation)
  rotate=$(read_setting system accelerometer_rotation)
  stay_awake=$(read_setting global stay_on_while_plugged_in)
  fixture_log=$(mktemp)
  node "$export_dir/examples/lingxia-showcase/conformance/tests/harness/android-device-fixture.mjs" \
    --device "$device" --port 0 >"$fixture_log" 2>"$out/android-fixture.stderr" &
  fixture_pid=$!
  url=$(fixture_url "$fixture_pid" "$fixture_log")
  port=${url##*:}
  reverse_port "${port%%/*}"
  fixture_args+=(--secret-arg "androidDevice=$url")
  rm -f "$fixture_log"
  fixture_log=""
fi

runs=()
for app in $apps; do runs+=("$app|release"); done
(( dev_smoke )) && runs+=("lingxia-showcase|debug")

status=0
summary="["
for entry in "${runs[@]}"; do
  app=${entry%%|*}
  profile=${entry##*|}
  project="$export_dir/examples/$app"
  result="$out/$app-$platform"
  [[ "$profile" == debug ]] && result+="-dev"
  mkdir -p "$result"
  session="readiness-$app-$profile"
  dev=(dev --background --platform "$platform" --name "$session")
  [[ "$profile" == release ]] && dev+=(--release)
  [[ -n "$device" ]] && dev+=(--device "$device")
  wake
  echo "Starting $app on $platform"
  started=0
  (cd "$project" && "$lingxia" "${dev[@]}") >"$result/dev.log" 2>&1 && started=1
  # A cold first build can outlast the dev start timeout; the second start
  # finds the target warm.
  if [[ $started == 0 ]] && grep -q "was not ready within" "$result/dev.log"; then
    wake
    echo "$app was not ready in time; starting once more"
    (cd "$project" && "$lingxia" "${dev[@]}") >>"$result/dev.log" 2>&1 && started=1
  fi
  if [[ $started == 0 ]]; then
    echo "$app did not start; see $result/dev.log" >&2
    status=1
    summary+="{\"app\":\"$app\",\"started\":false},"
    continue
  fi
  test=(--session "$session" test --preset "$platform" --arg "showcaseSha=$sha" --output-dir "$result/run" ${fixture_args[@]+"${fixture_args[@]}"})
  [[ "$profile" == debug ]] && test+=(--grep "$DEV_SMOKE")
  wake
  : >"$result/keyguard.jsonl"
  : >"$result/anr.jsonl"
  # A first launch syncs the dev bundle; restart once so the suite starts warm.
  if [[ "$platform" == android ]]; then
    (cd "$project" && "$lxdev" --session "$session" app restart) >>"$result/dev.log" 2>&1 || true
    sleep 5
  fi
  set +e
  (cd "$project/conformance" && "$lxdev" "${test[@]}") >"$result/test.log" 2>&1 &
  runner=$!
  watch=""
  if [[ "$platform" == android ]]; then
    keyguard_watch "$runner" "$result/run/events.jsonl" "$result/keyguard.jsonl" "$result/anr.jsonl" &
    watch=$!
  fi
  wait "$runner"
  code=$?
  # Only the watchdog: a bare wait would also wait for the device fixture.
  [[ -n "$watch" ]] && wait "$watch"
  set -e
  (cd "$project" && "$lxdev" --session "$session" logs --jsonl --limit 5000) >"$result/session.jsonl" 2>/dev/null || true
  if [[ "$platform" == android && "$profile" == release ]]; then
    for probe in GpuShareReceiverProbe GpuSliderProbe; do
      log="$result/$probe.log"
      if ! node "$export_dir/lingxia-sdk/android/tests/gpu/run-probe.mjs" --probe "$probe" --serial "$device" >"$log" 2>&1 ||
          ! grep -q '^PASS ' "$log"; then
        echo "$probe failed, see $log" >&2
        status=1
      fi
    done
  fi
  (cd "$project" && "$lingxia" dev stop "$session") >/dev/null 2>&1 || status=1
  if [[ "$platform" == android ]]; then adb -s "$device" uninstall "$package" >/dev/null 2>&1 || status=1; fi
  report="$result/run/report.json"
  coverage=1 covered=false logic_covered=false
  # A dev smoke is a subset: coverage is graded on the release suites.
  [[ "$profile" == debug ]] && coverage=0 covered=null logic_covered=null
  if [[ -f "$report" && "$profile" == release ]]; then
    node "$export_dir/examples/lingxia-showcase/conformance/tests/feature-coverage.mjs" \
      --report "$report" >"$result/feature-coverage.txt" 2>&1 && covered=true
    node "$project/conformance/tests/scripts/check-covers.mjs" "$report" \
      >"$result/logic-coverage.txt" 2>&1 && logic_covered=true
    if [[ "$covered" == true && "$logic_covered" == true ]]; then coverage=0; fi
  fi
  (( code != 0 || coverage != 0 )) && status=1
  counts=$(node -e '
    const r = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
    const renderers = {};
    for (const c of r.cases ?? []) for (const name of c.renderers ?? []) renderers[name] = (renderers[name] ?? 0) + 1;
    const lines = (file) => require("fs").readFileSync(file, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line));
    const locks = lines(process.argv[2]);
    const anrEvents = lines(process.argv[3]);
    const tainted = [...new Set([...locks, ...anrEvents].map((event) => event.case).filter(Boolean))];
    const actDropped = (r.cases ?? []).reduce((sum, c) => sum + (c.act_dropped ?? 0), 0);
    process.stdout.write(JSON.stringify({ passed: r.passed, failed: r.failed, skipped: r.skipped, timeout: r.timeout, total: (r.cases ?? []).length, renderers, actDropped, keyguardEvents: locks.length, anrEvents, lockTainted: tainted }));
  ' "$report" "$result/keyguard.jsonl" "$result/anr.jsonl" 2>/dev/null || echo '{}')
  if [[ "$counts" =~ \"actDropped\":[1-9] || "$counts" == '{}' || -s "$result/keyguard.jsonl" || -s "$result/anr.jsonl" ]]; then status=1; fi
  summary+="{\"app\":\"$app\",\"profile\":\"$profile\",\"started\":true,\"exit\":$code,\"featureCoverage\":$covered,\"logicCoverage\":$logic_covered,\"result\":$counts},"
  echo "$app: exit $code, $counts"
done
summary="${summary%,}]"
node -e 'const [rev,platform,device,apps,target] = process.argv.slice(1);
  console.log(JSON.stringify({rev,platform,device,androidTarget:JSON.parse(target),apps:JSON.parse(apps)}))' \
  "$sha" "$platform" "$device" "$summary" "$android_target" >"$out/summary.json"
echo "Summary: $out/summary.json"
(( keep )) || rm -rf "$export_dir"
exit $status
