#!/bin/sh
# One lxapp opening another: sh scripts/sheet.sh <output folder> <Runner .app>   (run where `lingxia dev` is not up yet)
# Builds the record shop as an lxapp of its own, puts it among the bundled lxapps of that Runner (use a copy you own),
# then has the home page open it as a sheet. Writes the window as it is, and each lxapp's page at full resolution.
set -eu
out=$1 runner=$2
mkdir -p "$out"
shop=$(mktemp -d "$PWD/../shop.XXXXXX")
trap 'rm -rf "$shop"' EXIT
cp -R i18n public shared package.json tsconfig.json theme.json lxapp.ts "$shop/"
mkdir "$shop/pages" && cp -R pages/records "$shop/pages/"
ln -s "$PWD/node_modules" "$shop/node_modules"
sed -e 's/"lakeside"/"record-shop"/' -e 's/"Lakeside"/"Record shop"/' -e 's/"trip"/"records"/' lxapp.json > "$shop/lxapp.json"
(cd "$shop" && lingxia build --release)
rm -rf "$runner/Contents/Resources/record-shop"
cp -R "$shop/dist" "$runner/Contents/Resources/record-shop"
lingxia dev --background --name website </dev/null
lx() { lxdev --session website "$@"; }
for lang in en zh; do
  lx simulate set --preset iphone-15-pro --appearance light --language "$lang" >/dev/null
  lx app restart >/dev/null
  sleep 2
  lx app nav reset home >/dev/null
  sleep 2
  lx page screenshot -o "$out/sheet-home-$lang.png" >/dev/null
  lx page click '[data-testid="open-0"]' >/dev/null
  sleep 3
  # The sheet is a window of its own over the phone's; frames.mjs checks its picture against these two.
  lx host windows | awk '/LingXia (Simulator|Sheet)/ { print $1, $7 }' | while read -r id name; do
    lx host screenshot --window "$id" -o "$out/window-$name-$lang.png" >/dev/null </dev/null
  done
  lx page screenshot --app record-shop -o "$out/sheet-shop-$lang.png" >/dev/null
  lx app close --app record-shop >/dev/null
done
