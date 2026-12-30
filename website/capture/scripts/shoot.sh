#!/bin/sh
# Pictures of single pages: sh scripts/shoot.sh <output folder> <preset> <light|dark> <page>...   each in English and Chinese
set -eu
out=$1 preset=$2 look=$3
shift 3
mkdir -p "$out"
lx() { lxdev --session website "$@" >/dev/null; }
for lang in en zh; do
  lx simulate set --preset "$preset" --appearance "$look" --language "$lang"
  # Text a page makes in its Logic is made once, so start the app again in this language.
  lx app restart
  sleep 2
  for name in "$@"; do
    lx app nav reset "$name"
    lx page wait
    sleep 1.5
    lx page screenshot -o "$out/$name-$preset-$look-$lang.png"
  done
done
