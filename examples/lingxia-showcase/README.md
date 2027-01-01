# lingxia-showcase

The kitchen-sink LingXia example: one host app (Android / iOS / macOS /
HarmonyOS / Windows) embedding the `lingxia-showcase` lxapp, which demos pages, the
`lx.*` API surface, View elements, media, file transfer, and the terminal.

Every page is a GPU View: a page's View is `index.tsx` beside its Logic in
`index.ts`, and renders natively. Pages build on Liuli (`@liulidesign/core`); shared
View code lives in `lxapp/shared` (charts, types). WebView pages live in
`../lingxia-showcase-web`.

`conformance/` is the `lingxia-conformance` lxapp the host also bundles: the
fixture pages automation opens (`spec-*`) and the automation suite itself
(`conformance/tests/`), which drives both lxapps.

`browser/` demos a browser host's system pages (History, Bookmarks, Downloads,
Settings): the `app.lingxia.browser` lxapp that `browser.webui` in `lingxia.yaml`
bundles, served by `lingxia-browser-shell`'s routes. A host without it hides them.

## Run

Once per clone, from this directory, with `lingxia` and `lxdev` on `PATH` (at the repo root,
`cargo build -p lingxia-cli -p lingxia-devtools-cli` after the first step below):

```bash
# The @lingxia packages every lxapp links to, built once
(cd ../../packages && npm install && npm run build)
# Each lxapp lingxia.yaml bundles; installing writes its types (`./$types`)
for dir in lxapp conformance browser terminal-settings ../lingxia-showcase-web ../jinshu-showcase ../huaping-showcase ../lingxia-game; do
  (cd "$dir" && npm install) || break
done
```

Then pick a platform:

```bash
lingxia dev --platform macos
lingxia dev --platform windows
lingxia dev --platform android
lingxia dev --platform ios
lingxia dev --platform harmony --release
```

`lingxia doctor` checks platform toolchains. Once a dev session is live, drive
it with `lxdev` (eval, screenshots, logs, and from `conformance/`,
`lxdev test --preset <platform>`) — see the skill's `cli/lxdev.md` and
`conformance/tests/README.md`.

Checks that need no device:

```sh
cd lxapp && npm run typecheck
node --experimental-strip-types --test ../tests/*.test.mjs
cargo test -p lingxia-example-echo --features testing
```

Device probes and renderer fixtures live with the Android SDK tests in
`lingxia-sdk/android/tests/gpu`; they are not part of the app bundle.

## Build

```bash
lingxia build --platform windows --release
```

The Windows executable is written to `../../target/release/LingXiaDemo.exe`.

## Sensor calibration

Open **API → Device → Sensor calibration**.

- **Level** moves the bubble toward the higher edge. Set zero, and the outer ring turns green within 1°.
- **Compass** keeps the screen heading at the top. Facing east, the red north needle points left.
- **Light trail** reads `useMotion({ mode: 'frame' }).current` in `paintFrame`. Tilt to draw, pause to hold the trace, or recenter to start from a new angle. With reduced motion enabled, press Start first.

A device without sensors shows the unavailable message and a disabled zero button.

## Credits

- **Big Buck Bunny** (video demo page) — © Blender Foundation,
  [CC-BY 3.0](https://creativecommons.org/licenses/by/3.0/),
  <https://peach.blender.org>. Streamed from Blender's official mirror.
- The app icon master lives in the repo-root `design/`, licensed with the repo (MIT).
