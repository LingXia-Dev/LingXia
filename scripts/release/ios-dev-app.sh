#!/usr/bin/env bash
# ios-dev-app.sh <version> <out-dir>: packs the iOS dev host `lingxia dev -p ios --release
# --build-only` built in the showcase as an unsigned lingxia-dev-<version>-ios-arm64.ipa.
set -euo pipefail

version="${1:?version}"
mkdir -p "${2:?output directory}"
out="$(cd "$2" && pwd)"
root="$(cd "$(dirname "$0")/../.." && pwd)"
source "$root/scripts/lib/cargo-target-dir.sh"
apps=("$(resolve_cargo_target_dir "$root")"/lingxia/ios/*.app)
[[ ${#apps[@]} -eq 1 && -d "${apps[0]}" ]] || { echo "Expected one built .app, found: ${apps[*]}" >&2; exit 1; }

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/Payload"
ditto "${apps[0]}" "$stage/Payload/$(basename "${apps[0]}")"
rm -f "$out/lingxia-dev-${version}-ios-arm64.ipa"
(cd "$stage" && zip -qry "$out/lingxia-dev-${version}-ios-arm64.ipa" Payload)
ls -lh "$out"
