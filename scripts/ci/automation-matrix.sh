#!/usr/bin/env bash

set -euo pipefail

is_true() {
  [[ "${1:-false}" == "true" ]]
}

windows=false
macos=false

if is_true "${FULL:-false}"; then
  windows=true
  macos=true
else
  if is_true "${CROSS_PLATFORM:-false}" \
    || is_true "${WINDOWS:-false}" \
    || is_true "${WINDOWS_ALL:-false}" \
    || is_true "${FRONTEND_SHARED:-false}" \
    || is_true "${REACT:-false}"; then
    windows=true
  fi

  if is_true "${CROSS_PLATFORM:-false}" \
    || is_true "${MACOS:-false}" \
    || is_true "${MACOS_ALL:-false}" \
    || is_true "${FRONTEND_SHARED:-false}" \
    || is_true "${REACT:-false}"; then
    macos=true
  fi
fi

entries=()

append_job() {
  local platform="$1"
  local os="$2"
  local exe="$3"
  local enabled="$4"
  local shards="$5"
  is_true "$enabled" || return 0

  if (( shards > 1 )); then
    for shard_index in $(seq 1 "$shards"); do
      entries+=("{\"platform\":\"$platform\",\"os\":\"$os\",\"exe\":\"$exe\",\"profile\":\"showcase\",\"shard\":\"${shard_index}/${shards}\",\"shard_index\":${shard_index}}")
    done
  else
    entries+=("{\"platform\":\"$platform\",\"os\":\"$os\",\"exe\":\"$exe\",\"profile\":\"showcase\",\"shard\":\"\",\"shard_index\":1}")
  fi
}

# Shard Windows (slowest E2E, plenty of Windows runner concurrency) into 3 shards: two
# ran past the suite's 1200 s budget. Keep macOS as 1 job so total macOS runner
# concurrency does not increase.
windows_shards=3
# A title filter can select a single test and leave one shard empty.
if [[ -n "${WINDOWS_GREP:-}" ]]; then
  windows_shards=1
fi
append_job windows windows-latest .exe "$windows" "$windows_shards"
echo "automation_windows=$windows"
echo "automation_macos=$macos"
# GitHub can expand the matrix before it skips a disabled job.
if is_true "$windows"; then
  joined=$(IFS=,; echo "${entries[*]}")
  echo "windows_matrix={\"include\":[$joined]}"
else
  echo 'windows_matrix={"include":[{"shard":"","shard_index":1}]}'
fi
append_job macos macos-latest '' "$macos" 1

if [[ "${#entries[@]}" -gt 0 ]]; then
  echo "automation=true"
  joined=$(IFS=,; echo "${entries[*]}")
  matrix="{\"include\":[$joined]}"
else
  echo "automation=false"
  # GitHub expands the matrix before evaluating the job condition.
  matrix='{"include":[{"platform":"windows","os":"windows-latest","exe":".exe","profile":"skipped","shard":"","shard_index":1}]}'
fi
echo "automation_matrix=$matrix"
