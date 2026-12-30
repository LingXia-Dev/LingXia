#!/bin/sh
# One save on the packing page, before and after, then the Inspector's window: sh scripts/runner.sh <output folder>
set -eu
out=$1 file=pages/packing/index.tsx
mkdir -p "$out"
lx() { lxdev --session website "$@"; }
ticks() { lx page snapshot | grep -c '✓'; }
# A picture of a save is only worth something if the save kept the ticks.
expect() { [ "$(ticks)" = "$1" ] || { echo "$lang: expected $1 ticked items $2, found $(ticks)" >&2; exit 1; }; }
source=$(cat $file)
trap 'printf "%s\n" "$source" > $file' EXIT
for lang in en zh; do
  lx simulate set --preset iphone-15-pro --appearance light --language "$lang" >/dev/null
  lx app restart >/dev/null
  sleep 2
  lx app nav reset packing >/dev/null
  lx page wait >/dev/null
  sleep 1
  # An item ticked before the save is still ticked after it.
  lx page click button --index 2 >/dev/null
  sleep 1
  expect 3 'before the save'
  lx page screenshot -o "$out/save-before-$lang.png" >/dev/null
  printf '%s\n' "$source" | sed 's/p-4 rounded-xl bg-surface/p-4 rounded-full bg-accent-soft/' > $file
  sleep 4
  expect 3 'after the save'
  lx page screenshot -o "$out/save-after-$lang.png" >/dev/null
  cmp -s "$out/save-before-$lang.png" "$out/save-after-$lang.png" && { echo "$lang: the save changed nothing" >&2; exit 1; }
  printf '%s\n' "$source" > $file
  sleep 3
done
# The planner loads its trip, so the Inspector has requests to list. It keeps old ones, also in a new window: clear them.
inspector() { lx host windows | awk '/Inspector/ { print $1 }'; }
[ -z "$(inspector)" ] || lx host key press w --modifier meta --window "$(inspector)" >/dev/null
lx host chrome --tap 'LingXia Inspector' >/dev/null
# Narrow, so its text is near its own size on the page.
lxdev desktop window resize --window "$(inspector)" --to 820,560 >/dev/null 2>&1 || echo 'the Inspector keeps its size' >&2
lx app restart >/dev/null
sleep 2
lx host key press k --modifier meta --window "$(inspector)" >/dev/null
sleep 1
lx app nav reset plan >/dev/null
sleep 3
lx host screenshot --window "$(inspector)" -o "$out/inspector.png" >/dev/null
# Closed again: while it is open, a test's presses do not reach the page.
lx host key press w --modifier meta --window "$(inspector)" >/dev/null
