#!/usr/bin/env bash
# Compile launch.storyboard into compiled/, which the CLI embeds and copies
# into every iOS app, so builds never need Interface Builder (ibtool needs the
# iOS platform installed). It names only plain bundle images the CLI writes, so
# one compiled copy serves every app:
#   LingXiaSplashGround     solid ground, stretched to fill
#   LingXiaLaunchMark       icon, centered at its @3x point size
#   LingXiaSplash           upright art, aspect-filled edge to edge
#   LingXiaSplashLandscape  landscape art, the same
# A variant for each set of art a host may have, so that none names an image
# the app lacks. Needs Xcode with the iOS platform. Run after editing the
# storyboard and commit compiled/.
set -euo pipefail
cd "$(dirname "$0")"
# The oldest iOS LingXia supports, so one compiled copy runs everywhere.
min_ios=17.0
rm -rf compiled
mkdir compiled
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
compile() {
  local name=$1 source="$work/$1.storyboard" args=() part log
  shift
  for part in "$@"; do args+=(-e "/<!-- $part -->/,/<!-- \/$part -->/d"); done
  sed -e '' ${args[@]+"${args[@]}"} launch.storyboard >"$source"
  # ibtool may exit 0 on errors, or non-zero with them in its log.
  if ! log=$(xcrun ibtool --errors --warnings --target-device iphone --target-device ipad \
    --minimum-deployment-target "$min_ios" --output-format human-readable-text \
    --compile "compiled/$name.storyboardc" "$source" 2>&1) ||
    grep -q "com.apple.ibtool.errors" <<<"$log"; then
    echo "$name:" >&2
    echo "$log" >&2
    exit 1
  fi
}
compile both
compile cover landscape
compile landscape cover
compile icon cover landscape
