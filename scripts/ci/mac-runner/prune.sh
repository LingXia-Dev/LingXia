#!/bin/bash
# prune.sh TARGET FLOOR_GB LIMIT_GB deletes kept build output until FLOOR_GB are free and TARGET is
# under LIMIT_GB: whole profiles, those first whose loss costs a pull request the least time.
set -uo pipefail

target=${1:?}
floor=${2:?}
limit=${3:?}

enough() {
  local free used
  free=$(df -g "$target" | awk 'NR == 2 { print $4 }')
  used=$(du -sg "$target" 2>/dev/null | cut -f1)
  ((free >= floor && ${used:-0} <= limit))
}

for part in lingxia spm corpus tmp aarch64-apple-ios/debug aarch64-apple-darwin debug aarch64-apple-ios release; do
  enough && exit 0
  [[ -e $target/$part ]] || continue
  echo "Low on disk: deleting the kept $part."
  rm -rf "${target:?}/$part"
done
enough && exit 0
find "$target" -mindepth 1 -maxdepth 1 -exec rm -rf {} +
