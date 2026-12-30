#!/bin/sh
# Records everything the landing page shows, from a running session of this lxapp on the Runner:
#   lingxia dev --background --name website && sh scripts/record.sh <output folder>
# Then, from website/: node capture/scripts/frames.mjs <output folder>
set -eu
out=$1
here=$(dirname "$0")
sh "$here/shoot.sh" "$out" iphone-15-pro light packing records chat board week trip journal
sh "$here/shoot.sh" "$out" iphone-15-pro dark board
sh "$here/shoot.sh" "$out" desktop-1440 light board wall records
sh "$here/shoot.sh" "$out" desktop-1440 dark wall
sh "$here/shoot.sh" "$out" ipad light board
sh "$here/runner.sh" "$out"
for lang in en zh; do sh "$here/loop.sh" "$out/loop-$lang" "$lang"; done

for look in light dark; do sh "$here/themes.sh" "$out" "$look" ember:#b6461c violet:#6d28d9 blue:#1d4ed8 teal:#0f766e; done
