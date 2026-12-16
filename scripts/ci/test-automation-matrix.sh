#!/usr/bin/env bash

set -euo pipefail

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

assert_case() {
  local name="$1"
  local expected_automation="$2"
  local expected_matrix="$3"
  shift 3

  local output
  output=$(env \
    WINDOWS_GREP= \
    FULL=false \
    CROSS_PLATFORM=false \
    MACOS=false \
    WINDOWS=false \
    MACOS_ALL=false \
    WINDOWS_ALL=false \
    FRONTEND_SHARED=false \
    REACT=false \
    "$@" \
    bash "$script_dir/automation-matrix.sh")

  local expected_windows=false expected_macos=false
  local windows_matrix='{"include":[{"shard":"","shard_index":1}]}'
  if [[ "$expected_matrix" == *'"platform":"windows"'* && "$expected_automation" == true ]]; then
    expected_windows=true
    windows_matrix=${expected_matrix/,$macos/}
  fi
  if [[ "$expected_matrix" == *'"platform":"macos"'* ]]; then expected_macos=true; fi
  grep -Fxq "automation_windows=$expected_windows" <<<"$output"
  grep -Fxq "automation_macos=$expected_macos" <<<"$output"
  grep -Fxq "windows_matrix=$windows_matrix" <<<"$output"

  local actual_automation
  actual_automation=$(sed -n 's/^automation=//p' <<<"$output")
  local actual_matrix
  actual_matrix=$(sed -n 's/^automation_matrix=//p' <<<"$output")

  if [[ "$actual_automation" != "$expected_automation" || "$actual_matrix" != "$expected_matrix" ]]; then
    echo "matrix case failed: $name" >&2
    echo "expected automation=$expected_automation matrix=$expected_matrix" >&2
    echo "actual   automation=$actual_automation matrix=$actual_matrix" >&2
    return 1
  fi
}

windows_1='{"platform":"windows","os":"windows-latest","exe":".exe","profile":"showcase","shard":"1/3","shard_index":1}'
windows_2='{"platform":"windows","os":"windows-latest","exe":".exe","profile":"showcase","shard":"2/3","shard_index":2}'
windows_3='{"platform":"windows","os":"windows-latest","exe":".exe","profile":"showcase","shard":"3/3","shard_index":3}'
macos='{"platform":"macos","os":"macos-latest","exe":"","profile":"showcase","shard":"","shard_index":1}'
windows="$windows_1,$windows_2,$windows_3"

assert_case none false \
  '{"include":[{"platform":"windows","os":"windows-latest","exe":".exe","profile":"skipped","shard":"","shard_index":1}]}'
assert_case cross-platform true \
  "{\"include\":[$windows,$macos]}" CROSS_PLATFORM=true
assert_case macos-contract-change true \
  "{\"include\":[$macos]}" MACOS=true
assert_case macos-all true \
  "{\"include\":[$macos]}" MACOS_ALL=true
assert_case windows-contract-change true \
  "{\"include\":[$windows]}" WINDOWS=true
assert_case windows-all true \
  "{\"include\":[$windows]}" WINDOWS_ALL=true
assert_case windows-filtered true \
  "{\"include\":[${windows_1/1\/3/}]}" WINDOWS_ALL=true WINDOWS_GREP="a first page"
assert_case shared-frontend true \
  "{\"include\":[$windows,$macos]}" FRONTEND_SHARED=true
assert_case react true \
  "{\"include\":[$windows,$macos]}" REACT=true
assert_case full true \
  "{\"include\":[$windows,$macos]}" FULL=true

echo "automation matrix cases passed"
