#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 0 ]]; then
  echo "Usage: $0" >&2
  echo "Environment: RUNNER_VERSION, RUNNER_TARGET_DIR, RUNNER_BUILD_PROFILE (release|debug), LINGXIA_BIN, CARGO_BIN, NPM_BIN" >&2
  exit 2
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../../.." && pwd)"
# The Runner is versioned with the CLI (tools version), independent of the SDK
# crates' [workspace.package] version — so read the Runner's own package version.
RUNNER_CARGO_TOML="$SCRIPT_DIR/native/Cargo.toml"

read_tools_version() {
  awk -F'"' '/^version = "/ { print $2; exit }' "$RUNNER_CARGO_TOML"
}

RUNNER_VERSION="${RUNNER_VERSION:-$(read_tools_version)}"
if [[ -z "$RUNNER_VERSION" ]]; then
  echo "ERROR: failed to read runner (tools) version from $RUNNER_CARGO_TOML" >&2
  exit 1
fi
TARGET_DIR="${RUNNER_TARGET_DIR:-$HOME/.lingxia/runner/$RUNNER_VERSION}"
TARGET_PARENT="$(dirname "$TARGET_DIR")"
TMP_TARGET_DIR="$TARGET_PARENT/.tmp-runner-$RUNNER_VERSION-$$"
BACKUP_TARGET_DIR="$TARGET_PARENT/.prev-runner-$RUNNER_VERSION-$$"
# Release by default, like the published Runner: a debug Runner renders GPU
# pages tens of times slower and reads as a performance bug.
BUILD_PROFILE="${RUNNER_BUILD_PROFILE:-release}"
case "$BUILD_PROFILE" in
  release) BUILD_ARGS=(--release) ;;
  debug) BUILD_ARGS=() ;;
  *)
    echo "ERROR: unsupported RUNNER_BUILD_PROFILE: $BUILD_PROFILE (expected debug or release)" >&2
    exit 2
    ;;
esac
LINGXIA_BIN="${LINGXIA_BIN:-lingxia}"
CARGO_BIN="${CARGO_BIN:-cargo}"
NPM_BIN="${NPM_BIN:-npm}"
BRIDGE_DIR="$ROOT_DIR/packages/lingxia-webview"
BRIDGE_RUNTIME="$BRIDGE_DIR/dist/bridge-runtime.es2020.js"

case "$TARGET_DIR" in
  "$HOME/.lingxia/runner/"*) ;;
  *)
    echo "ERROR: refusing to clear non-runner directory: $TARGET_DIR" >&2
    exit 2
    ;;
esac

if ! command -v "$CARGO_BIN" >/dev/null 2>&1; then
  echo "ERROR: missing cargo: $CARGO_BIN" >&2
  exit 1
fi

if ! command -v "$NPM_BIN" >/dev/null 2>&1; then
  echo "ERROR: missing npm: $NPM_BIN" >&2
  exit 1
fi

# Build + use the CLI from this repo so the Runner is built by the matching
# toolchain and `--with-provider` (LINGXIA_WITH_PROVIDERS) injection applies.
# shellcheck source=/dev/null
source "$ROOT_DIR/scripts/lib/lingxia.sh"
ensure_lingxia "$ROOT_DIR"
# shellcheck source=../../../scripts/lib/cargo-target-dir.sh
source "$ROOT_DIR/scripts/lib/cargo-target-dir.sh"
# shellcheck source=../../../scripts/lib/swift-bridge.sh
source "$ROOT_DIR/scripts/lib/swift-bridge.sh"
TARGET_BASE="$(resolve_cargo_target_dir "$SCRIPT_DIR" "$ROOT_DIR/Cargo.toml")"
APP_OUT="$TARGET_BASE/lingxia/macos"

# Other macOS projects (`lingxia dev -p macos`) build into the same directory, so only
# the Runner's own bundles go.
RUNNER_BUNDLES=("LingXia Runner.app" "LingXiaRunner.app")

echo "==> Cleaning Runner build outputs"
rm -rf "$SCRIPT_DIR/.build" "$SCRIPT_DIR/.lingxia"
for bundle in "${RUNNER_BUNDLES[@]}"; do rm -rf "$APP_OUT/$bundle"; done

echo "==> Building bridge runtime"
(
  cd "$BRIDGE_DIR"
  "$NPM_BIN" run build:bridge-runtime
)

if [[ ! -f "$BRIDGE_RUNTIME" ]]; then
  echo "ERROR: bridge runtime not found after build: $BRIDGE_RUNTIME" >&2
  exit 1
fi

# Stage it before the Swift build: the build plugin syncs it too late for
# SwiftPM's plan-time `.copy("Resources")`, so on a clean checkout it would be
# absent from the bundle and lx://assets/bridge-runtime.js would 404.
cp "$BRIDGE_RUNTIME" "$SCRIPT_DIR/Sources/Resources/bridge-runtime.js"

# devices.json is generated from the shared source (the build-tool plugin also
# syncs it, but too late for the plan-time .copy). Stage it up front like the
# bridge runtime so a clean checkout bundles it.
cp "$ROOT_DIR/tools/lingxia-runner/devices.json" "$SCRIPT_DIR/Sources/Resources/devices.json"

echo "==> Generating apple SDK resources (i18n + icons)"
# Same step bootstrap-apple-sdk / `cargo xtask sdk` run: without it a new or
# changed design/icons/svg or i18n YAML never reaches the runner bundle.
(
  cd "$ROOT_DIR"
  "$LINGXIA_BIN" gen i18n \
    --input i18n --no-rust --no-android --no-harmony \
    --ios-out lingxia-sdk/apple/Sources/Resources
  "$LINGXIA_BIN" gen icons \
    --input design/icons/svg \
    --ios-out lingxia-sdk/apple/Sources/Resources/icons
)

# SwiftPM resolves the apple SDK's generated bridge targets before the build
# plugin compiles anything, so a fresh checkout needs them first.
ensure_swift_bridge "$ROOT_DIR"

echo "==> Building Runner ($BUILD_PROFILE)"
# Standalone Swift Package: one `lingxia build` runs the Swift build whose plugin
# compiles the native lib, picking up LINGXIA_WITH_PROVIDERS injection.
(
  cd "$SCRIPT_DIR"
  "$LINGXIA_BIN" build ${BUILD_ARGS[@]+"${BUILD_ARGS[@]}"}
)

# The bundle name follows the package's display name ("LingXia Runner.app"
# or "LingXiaRunner.app"); both were removed above, so the one there is this build's.
APP_SRC=""
for bundle in "${RUNNER_BUNDLES[@]}"; do
  if [[ -d "$APP_OUT/$bundle" ]]; then APP_SRC="$APP_OUT/$bundle"; break; fi
done
if [[ -z "$APP_SRC" || ! -d "$APP_SRC" ]]; then
  echo "ERROR: built app not found in $APP_OUT" >&2
  exit 1
fi
APP_NAME="$(basename "$APP_SRC")"

echo "==> Installing $APP_NAME to $TARGET_DIR"
rm -rf "$TMP_TARGET_DIR" "$BACKUP_TARGET_DIR"
mkdir -p "$TMP_TARGET_DIR"
cp -R "$APP_SRC" "$TMP_TARGET_DIR/"
# What this Runner is. `lingxia dev` matches it on dev-session protocol, and
# records the commit so a later checkout can see whether Runner sources moved.
RUNNER_COMMIT="$(git -C "$ROOT_DIR" rev-parse HEAD 2>/dev/null || true)"
PROTOCOL_FILE="$ROOT_DIR/crates/lingxia-control-protocol/src/lib.rs"
RUNNER_PROTOCOL="$(awk -F= '/DEV_SESSION_PROTOCOL_VERSION: u32/ { gsub(/[^0-9]/, "", $2); print $2; exit }' "$PROTOCOL_FILE")"
STAMP="\"version\":\"$RUNNER_VERSION\""
[[ -n "$RUNNER_COMMIT" ]] && STAMP+=",\"commit\":\"$RUNNER_COMMIT\""
[[ -n "$RUNNER_PROTOCOL" ]] && STAMP+=",\"protocol\":$RUNNER_PROTOCOL"
STAMP+=",\"profile\":\"$BUILD_PROFILE\""
printf '{%s}\n' "$STAMP" > "$TMP_TARGET_DIR/runner-build.json"
mkdir -p "$TARGET_PARENT"
if [[ -e "$TARGET_DIR" ]]; then
  mv "$TARGET_DIR" "$BACKUP_TARGET_DIR"
fi
mv "$TMP_TARGET_DIR" "$TARGET_DIR"
rm -rf "$BACKUP_TARGET_DIR"

echo "Done: $TARGET_DIR/$APP_NAME"
