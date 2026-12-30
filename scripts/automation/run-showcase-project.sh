#!/usr/bin/env bash
# Run after building the web packages and putting the matching CLIs on PATH.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
sha=$(git rev-parse HEAD)
case "$1" in
  contract)
    cd "$root/examples/lingxia-showcase"
    suite=tests/contract
    ids=(CONTRACT-001 CONTRACT-002 CONTRACT-003)
    ;;
  web)
    cd "$root/examples/lingxia-showcase-web"
    suite=tests/pages/bridge.test.ts
    ids=(BRIDGE-002 BRIDGE-003)
    ;;
  gallery)
    cd "$root/packages/liuli/gallery"
    suite=zz-tests/gallery.test.ts
    ids=(GALLERY-SLIDER-001 GALLERY-SEARCH-001)
    ;;
  *) exit 2 ;;
esac
platform=$2
out="$root/examples/lingxia-showcase/conformance/test-results/$1/$platform"
session="quality-$1-$platform-$$"
host=$PWD
trap 'cd "$host" && lingxia dev stop "$session"' EXIT
target=runner
if [[ $1 == contract ]]; then target=$platform; fi
lingxia dev --background --platform "$target" --name "$session"
args=()
if [[ $1 == contract ]]; then
  cd conformance
  args+=(--openapi tests/contract/devices.openapi.yaml --covers-manifest tests/contract/coverage.yaml)
fi
for id in "${ids[@]}"; do args+=(--id "$id"); done
lxdev --session "$session" test "$suite" --forbid-only --profile empty "${args[@]}" \
  --arg "showcaseSha=$sha" --arg "platform=$platform" --output-dir "$out"
node "$root/scripts/automation/check-project.mjs" "$out/report.json" "$sha" "$platform" "$1" "$out/gallery-evidence.json"
