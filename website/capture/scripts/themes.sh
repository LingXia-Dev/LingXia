#!/bin/sh
# The planner in other accents: sh scripts/themes.sh <output folder> <light|dark> <name>:<accent>...
set -eu
out=$1 look=$2
shift 2
mkdir -p "$out"
lx() { lxdev --session website "$@" >/dev/null; }
theme=$(cat theme.json)
trap 'printf "%s\n" "$theme" > theme.json' EXIT
lx simulate set --preset iphone-15-pro --appearance "$look"
for pick in "$@"; do
  printf '{ "accent": "%s" }\n' "${pick#*:}" > theme.json
  sleep 3
  for lang in en zh; do
    lx simulate set --language "$lang"
    lx app nav reset plan
    lx page wait
    sleep 1.5
    lx page screenshot -o "$out/theme-${pick%%:*}-$look-$lang.png"
  done
done
