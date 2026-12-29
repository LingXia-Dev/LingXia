#!/usr/bin/env bash
# From the repository root. Default checks do not compile packages or SDKs.
set -euo pipefail
case "${1:-}" in
  ""|--rust) ;;
  --integration)
    # Keep the LingXia toolchain and override only the cloud client's direct
    # workspace dependencies for this command. Never change either manifest.
    cloud=${LINGXIA_CLOUD_DIR:-../lingxia-cloud-client}
    manifest="$cloud/Cargo.toml"
    if [[ ! -f "$manifest" ]]; then
      echo "Set LINGXIA_CLOUD_DIR to the cloud client checkout" >&2
      exit 2
    fi
    patches=()
    for crate in lxapp host-config error service platform update; do
      patches+=(--config "patch.crates-io.lingxia-$crate.path='${PWD}/crates/lingxia-$crate'")
    done
    # A stale lock can silently prefer registry releases over a patch.
    deps=$(cargo "${patches[@]}" tree --manifest-path "$manifest" -p lingxia-cloud-client --features cloud --depth 1 --prefix none)
    for crate in lxapp host-config error service platform update; do
      if ! grep -Fq "($PWD/crates/lingxia-$crate)" <<<"$deps"; then
        echo "cloud client did not resolve local lingxia-$crate" >&2
        exit 1
      fi
    done
    bash scripts/ci/cargo-test-required.sh "${patches[@]}" --manifest-path "$manifest" -p cloud-mockd --lib -- \
      compatibility_tests:: select_the_highest_version_after_range_and_runtime_filters \
      daemon::tests::check_update_ draft_channel_returns_same_version
    cargo "${patches[@]}" test --manifest-path "$manifest" -p lingxia-cloud-client --features cloud \
      --test update_anonymous --test update_plugin --test update_signing_chain --no-fail-fast
    exit 0
    ;;
  *) echo "usage: bash scripts/ci/verify-runtime-compat.sh [--rust|--integration]" >&2; exit 2 ;;
esac

base=$(git merge-base "${BASE_REF:-origin/main}" HEAD)
git diff --check "$base"
while IFS= read -r -d '' source; do
  rustfmt --edition 2024 --config skip_children=true --check "$source"
done < <(git diff --name-only --diff-filter=ACMR -z "$base" -- '*.rs' ':!crates/lingxia-view/src/protocol/generated.rs')
if [[ ${1:-} == --rust && ! -f packages/lingxia-logic/dist/error.js ]]; then
  npm --prefix packages run build --workspace @lingxia/logic
fi
node contracts/view/generate.mjs --check
node --test scripts/release/verify-view-contract.test.mjs

if [[ ${1:-} != --rust ]]; then exit 0; fi
# Keep the compatibility gate independent of the full platform and CLI suites.
required=(bash scripts/ci/cargo-test-required.sh)
"${required[@]}" -p lingxia-update --lib -- lxapp::tests::exact_ response_floor runtime_floor readable_line \
  plugin_version_req exact_open older_version only_draft republish unreadable_versions
"${required[@]}" -p lingxia-control-protocol --features project --lib -- \
  a_host_loads_an_older a_line_outside_the_window an_older_lxapp_inside_the_window \
  min_runtime_must_be_exact packages_must_match_min_runtime
"${required[@]}" -p lingxia-lxapp --lib -- \
  runtime_floor a_package_this_runtime plugin_manifest_allows incompatible_download trial_retries exact_open_preserves failed_first_install pending_update a_host_upgrade_supersedes cleaning_a_stale_download plugin::snapshot:: \
  plugin::bundled_tests:: preflight::tests:: restaging_retires missing_trial only_unstarted_trials
"${required[@]}" -p lingxia-cli --bin lingxia -- compat::tests:: host_assets::view_contract:: \
  commands::publish::plugins:: locked_plugins_ship published_pages_and_catalogues lxapp_publish_ \
  published_versions_have_one_spelling build_target_window min_runtime
"${required[@]}" -p lingxia-view --lib --features hot-swap,gpu -- \
  unknown_contracts_are_rejected published_page_cannot_import
LX_VIEW_040=$(mktemp)
export LX_VIEW_040
trap 'unlink "$LX_VIEW_040"' EXIT
git show lingxia-view-v0.40.0:crates/lingxia-view/src/session/tests/runtime.js > "$LX_VIEW_040"
bash scripts/ci/cargo-test-required.sh -p lingxia-view --lib --features hot-swap,gpu render_published_040_runtime -- --ignored
