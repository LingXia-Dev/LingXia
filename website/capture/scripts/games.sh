#!/bin/sh
# The four games of examples/lingxia-game, in both languages: run in a copy of that project, with `lingxia dev` up.
#   sh games.sh <output folder>
# The copy draws at its best, not at its phone settings: PHONE = false in components/coaster/core/gpu.js, with the clouds
# of the low tier (the large ones sometimes leave the sky black), MAX_SCALE = 2 in pages/coaster, maxScale={3} in
# pages/planet and pages/marble.
set -eu
out=$1
mkdir -p "$out"
lx() { lxdev --session website "$@"; }
shot() { lx page screenshot -o "$out/$1.png" >/dev/null; }
press() { lx page click "[data-testid=\"$1\"]" >/dev/null; }
go() { lx app nav reset "$1" >/dev/null; sleep 4; }
for lang in en zh; do
  lx simulate set --preset iphone-15-pro --language "$lang" >/dev/null
  lx app restart >/dev/null
  sleep 2
  go planet
  # The forest is kept, so the second language finds it grown.
  [ "$lang" = zh ] || for round in 1 2 3; do
    for tree in 1 2 3 4 5 6; do press planet-sow; done
    for rain in 1 2 3; do press planet-water; sleep 1; done
  done
  sleep 2
  shot "game-planet-$lang"
  go marble
  press marble-left
  sleep 1
  shot "game-marble-$lang"
  go pond
  # Its canvas is no control, so a short drag stands in for a tap that drops food.
  for food in 1 2 3; do lx page drag '[data-testid="pond"]' --by 2,2 --duration-ms 60 >/dev/null; sleep 1; done
  sleep 1
  shot "game-pond-$lang"
  lx simulate set --preset desktop-1440 >/dev/null
  sleep 1
  lx app nav reset coaster >/dev/null
  # The park builds in stages; its buttons come last.
  n=0
  until lx page snapshot | grep -q 'Ride it\|坐上去'; do n=$((n + 1)); [ $n -lt 45 ] || { echo 'the park did not open' >&2; exit 1; }; sleep 1; done
  sleep 2
  shot "game-coaster-$lang"
done
