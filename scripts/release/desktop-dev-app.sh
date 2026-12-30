#!/usr/bin/env bash
# desktop-dev-app.sh <macos|windows> <arch> <version> <out-dir>: packages the showcase with the
# built CLI as lingxia-dev-<version>-<platform>-<arch>.zip, and checks that it opens.
set -euo pipefail

platform="${1:?macos or windows}"
arch="${2:?arch}"
version="${3:?version}"
mkdir -p "${4:?output directory}"
out="$(cd "$4" && pwd)"
root="$(cd "$(dirname "$0")/../.." && pwd)"
source "$root/scripts/lib/cargo-target-dir.sh"
cli="$(resolve_cargo_target_dir "$root")/debug/lingxia"
cd "$root/examples/lingxia-showcase"
rm -rf "dist/$platform"

only() {
  [[ $# -eq 1 && -e "$1" ]] || { echo "Expected one package, found: $*" >&2; exit 1; }
  printf '%s\n' "$1"
}

stage="$(mktemp -d)"
trap 'rm -rf "$stage" || true' EXIT

case "$platform" in
  macos)
    "$cli" package --platform macos --macos-arch "$arch" --env dev
    zip="$(only dist/macos/*-macos.zip)"
    ditto -x -k "$zip" "$stage"
    app="$(only "$stage"/*.app)"
    exe="$app/Contents/MacOS/$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")"
    lipo "$exe" -verify_arch "$arch"
    codesign --verify --deep --strict "$app"
    # macOS kills an app that claims these without a provisioning profile.
    if codesign -d --entitlements - --xml "$app" 2>/dev/null | grep -q 'com\.apple\.developer\.'; then
      echo "The app claims an entitlement only a provisioning profile grants" >&2
      exit 1
    fi
    if codesign -dv "$app" 2>&1 | grep -q 'flags=.*runtime'; then
      spctl --assess --type execute --verbose "$app"
    fi
    label="$([[ "$arch" == x86_64 ]] && echo x64 || echo "$arch")"
    ;;
  windows)
    "$cli" package --platform windows --format zip --env dev
    zip="$(only dist/windows/*-portable.zip)"
    # Git's shell has no unzip, and its own tar reads no zip; the system's does.
    "$(cygpath -u "$SYSTEMROOT")/System32/tar.exe" -xf "$zip" -C "$stage"
    exe="$(only "$stage"/*.exe)"
    label="$arch"
    ;;
  *) echo "Unknown platform: $platform" >&2; exit 2 ;;
esac

# An Intel build needs Rosetta on Apple silicon, which a GitHub Mac may lack.
if [[ "$platform" != macos || "$(uname -m)" == "$arch" ]]; then
  "$exe" > "$stage/run.log" 2>&1 &
  pid=$!
  sleep 15
  if ! kill -0 "$pid" 2>/dev/null; then
    echo "The packaged app ended within 15 s:" >&2
    tail -50 "$stage/run.log" >&2
    exit 1
  fi
  if [[ "$platform" == windows ]]; then
    # A window app does not end on the signal Git's shell sends, and waiting for it never returns.
    MSYS_NO_PATHCONV=1 taskkill /F /T /PID "$(cat "/proc/$pid/winpid")"
  else
    kill "$pid" || true
    wait "$pid" 2>/dev/null || true
  fi
fi

cp "$zip" "$out/lingxia-dev-${version}-${platform}-${label}.zip"
ls -lh "$out"
