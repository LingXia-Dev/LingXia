#!/usr/bin/env bash

set -euo pipefail

usage() {
  cat <<'EOF'
Build LingXia Harmony SDK HAR.

Usage:
  build.sh [--skip-rust] [--cli LINGXIA]

Notes:
  This script only builds the Harmony HAR. Rust .so build is handled by app-side
  LingXia CLI builds, so --skip-rust is accepted only
  for compatibility and has no effect here.
EOF
}

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LINGXIA_ROOT="$SCRIPT_DIR/../.."

CLI=()
while (($#)); do
  case "$1" in
    --cli)
      CLI=(--cli "${2:?--cli needs a file}")
      shift
      ;;
    --skip-rust)
      echo "ℹ️  --skip-rust has no effect in lingxia-sdk/harmony/build.sh (no Rust compile stage)."
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      usage >&2
      exit 1
      ;;
  esac
  shift
done

echo "Building Harmony HAR via cargo xtask sdk ..."
(cd "$LINGXIA_ROOT" && cargo xtask sdk \
  --platform harmony \
  --out "$LINGXIA_ROOT/target/sdk-harmony-build" ${CLI[@]+"${CLI[@]}"})

HAR_OUT="$LINGXIA_ROOT/target/ohpm/lingxia.har"
if [[ ! -f "$HAR_OUT" ]]; then
  echo "❌ HAR not found: $HAR_OUT" >&2
  exit 1
fi
echo "✅ HAR published to $HAR_OUT"
