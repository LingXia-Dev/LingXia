#!/usr/bin/env bash
# From the repository root. Default checks do not compile packages or SDKs.
set -euo pipefail
case "${1:-}" in
  ""|--rust) ;;
  *) echo "usage: bash scripts/ci/verify-runtime-compat.sh [--rust]" >&2; exit 2 ;;
esac

base=$(git merge-base "${BASE_REF:-origin/main}" HEAD)
git diff --check "$base"
while IFS= read -r -d '' source; do
  rustfmt --edition 2024 --config skip_children=true --check "$source"
done < <(git diff --name-only --diff-filter=ACMR -z "$base" -- '*.rs' ':!crates/lingxia-view/src/protocol/generated.rs')
node contracts/view/generate.mjs --check
node --test scripts/release/verify-view-contract.test.mjs

if [[ ${1:-} != --rust ]]; then exit 0; fi
cargo test -p lingxia-update --lib
cargo test -p lingxia-control-protocol --features project --lib
cargo test -p lingxia-lxapp --lib
cargo test -p lingxia-cli --bin lingxia
cargo test -p lingxia-view --lib --features hot-swap,gpu
LX_VIEW_040=$(mktemp)
export LX_VIEW_040
trap 'unlink "$LX_VIEW_040"' EXIT
git show lingxia-view-v0.40.0:crates/lingxia-view/src/session/tests/runtime.js > "$LX_VIEW_040"
bash scripts/ci/cargo-test-required.sh -p lingxia-view --lib --features hot-swap,gpu render_published_040_runtime -- --ignored
