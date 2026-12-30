#!/bin/sh
# Records the glass buttons parting, one picture a step: sh scripts/loop.sh <output folder> <language>
set -eu
out=$1
mkdir -p "$out"
lx() { lxdev --session website "$@" >/dev/null; }
lx simulate set --preset desktop-1280 --appearance dark --language "$2"
lx app nav reset shore
lx page wait
sleep 2
i=0
while [ $i -le 24 ]; do
  lx page screenshot -o "$out/$(printf %02d $i).png"
  lx page click '[data-testid=step]'
  sleep 0.4
  i=$((i + 1))
done
