#!/usr/bin/env bash

set -euo pipefail

timeout_seconds=${1:-600}
# LXDEV_TEST_TAG, when set, is passed as `lxdev test --tag` (CI: '!perf').
# LXDEV_TEST_LAST_FAILED, when set, names a report whose failures alone are rerun.
repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
showcase_root="$repo_root/examples/lingxia-showcase"
conformance_root="$showcase_root/conformance"
# shellcheck source=../lib/cargo-target-dir.sh
source "$repo_root/scripts/lib/cargo-target-dir.sh"
cargo_target_dir=$(resolve_cargo_target_dir "$repo_root")
lingxia="$cargo_target_dir/debug/lingxia"
lxdev="$cargo_target_dir/debug/lxdev"

fixture_pid=""
fixture_log=""
session_name="showcase-macos"
cleanup() {
  if [[ -n "$session_name" ]]; then
    (cd "$showcase_root" && "$lingxia" dev stop "$session_name") >/dev/null 2>&1 || true
  fi
  if [[ -n "$fixture_log" ]]; then rm -f "$fixture_log"; fi
  [[ -n "$fixture_pid" ]] && kill "$fixture_pid" >/dev/null 2>&1 || true
}
trap cleanup EXIT

# The transfer contracts need a server that answers deterministically; without
# it they register as pending rather than silently passing.
fixture_log=$(mktemp)
node "$conformance_root/tests/harness/http-fixture.mjs" --port 0 >"$fixture_log" 2>&1 &
fixture_pid=$!
for _ in $(seq 1 50); do
  fixture_base=$(head -1 "$fixture_log" 2>/dev/null || true)
  [[ -n "$fixture_base" ]] && break
  sleep 0.1
done
if [[ -z "$fixture_base" ]]; then
  echo 'HTTP fixture did not start; transfer specs will register as pending.' >&2
fi

if [[ "${LINGXIA_CI_RESOLVED_CLI:-}" == 1 ]]; then
  (cd "$repo_root" && bash scripts/ci/resolve-cli.sh --dest "$cargo_target_dir/debug" --profile release)
else
  echo 'Building automation CLIs from the current checkout...'
  (cd "$repo_root" && cargo build -p lingxia-cli -p lingxia-devtools-cli)
fi
(cd "$showcase_root" && "$lingxia" doctor --platform macos)

dev_args=(dev --background --platform macos --name "$session_name")

result_dir="$conformance_root/test-results/automation/macos"
mkdir -p "$result_dir"
echo "Starting macOS Showcase..."
# Returns once the session is ready; a failed or timed-out start has
# already stopped what it started and exits non-zero with its log.
(cd "$showcase_root" && "$lingxia" "${dev_args[@]}")

echo "Running macOS Showcase automation..."
# The report already names this shard's failures; sharding them again would drop some.
selection=()
if [[ -n "${LXDEV_TEST_LAST_FAILED:-}" ]]; then
  selection=(--last-failed "$LXDEV_TEST_LAST_FAILED")
elif [[ -n "${SHOWCASE_IDS:-}" ]]; then
  read -r -a ids <<< "$SHOWCASE_IDS"
  for id in "${ids[@]}"; do selection+=(--id "$id"); done
elif [[ -n "${LXDEV_TEST_SHARD:-}" ]]; then
  selection=(--shard "$LXDEV_TEST_SHARD")
fi
set +e
(
  cd "$conformance_root"
  # The macos preset of conformance/lxdev.json: the entry, --forbid-only and the
  # platform arg.
  "$lxdev" --session "$session_name" test --preset macos \
    --timeout-secs "$timeout_seconds" \
    ${GITHUB_SHA:+--arg "showcaseSha=$GITHUB_SHA"} \
    ${LXDEV_TEST_TAG:+--tag "$LXDEV_TEST_TAG"} \
    ${selection[@]+"${selection[@]}"} \
    ${fixture_base:+--arg "httpBase=$fixture_base"} \
    --output-dir "test-results/automation/macos"
)
  test_status=$?
  set -e
  "$lxdev" status || true

  if (( test_status != 0 )); then
    # Capture the blocked native thread before cleanup kills the host. Limit
    # collection to app executables built in this repository checkout.
    while read -r runtime_pid; do
      /usr/bin/sample "$runtime_pid" 3 -file "$result_dir/native-sample-$runtime_pid.txt" || true
    done < <(ps -axo pid=,comm= | awk -v root="$repo_root/" \
      'index($0, root) && /\/Contents\/MacOS\// { print $1 }')
  fi

  (cd "$showcase_root" && "$lxdev" logs --jsonl --limit 5000) > "$result_dir/session.jsonl"
  error_logs=$(cd "$showcase_root" && "$lxdev" logs --level error --jsonl --limit 1000)
  # Filter error-level logs that the conformance specs intentionally provoke:
  # - canvas negative tests (VIEW_CANVAS: ... was ignored (invalid|valid CSS, not supported))
  # - page failure & recovery tests (spec-fault, spec-unloadable, spec-stall, spec-break)
  # - View budget timeout recovery test (PERF-FAIL-001 on perf-lab)
  unexpected_errors=$(printf '%s\n' "$error_logs" | node -e '
    const fs = require("node:fs");
    const lines = fs.readFileSync(0, "utf8").split(/\r?\n/).filter(Boolean);
    const expected = (entry) => {
      const data = entry?.data ?? {};
      const target = String(data.target ?? "");
      const message = String(data.message ?? "");
      const path = String(data.path ?? "");
      if (target === "lingxia_view" && /^VIEW_CANVAS: .* was ignored \((invalid|valid CSS, not supported)\)/.test(message)) {
        return true;
      }
      if (path === "pages/spec-style/index.js" && message.startsWith("VIEW_COLOR: ")) {
        return true;
      }
      if (target === "lingxia::page_failed") {
        if (/^pages\/spec-(fault|unloadable|stall|break)\//.test(path)) return true;
        if (path === "pages/perf-lab/index.js" && message.includes("VIEW_TIMEOUT")) return true;
      }
      return false;
    };
    const out = [];
    for (const line of lines) {
      try {
        if (!expected(JSON.parse(line))) out.push(line);
      } catch {
        out.push(line);
      }
    }
    if (out.length) process.stdout.write(out.join("\n") + "\n");
  ')
  if [[ -n "$unexpected_errors" ]]; then
    echo "Unexpected error-level macOS session logs:" >&2
    echo "$unexpected_errors" >&2
    exit 1
  fi
  if (( test_status != 0 )); then
    exit "$test_status"
  fi

echo "Stopping macOS Showcase..."
(cd "$showcase_root" && "$lingxia" dev stop "$session_name")

session_name=""
echo 'macOS Showcase automation passed.'
