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

## Speech Lab

Open **API → Media → Speech Lab** in the native showcase host. The
`com.example.speech` extension is restricted to the showcase app. A generic
Runner without that extension cannot install this bundle.

### Offline

Select **On device**, choose a language, and tap **Download model**. Logic downloads
it with `lx.network.download`; the extension verifies and unpacks it.
The first download includes Silero VAD (1.85 MiB), shared across all
languages. Chinese adds 35.52 MiB, English adds 31.85 MiB. Allow space for
the compressed download and unpacked model during installation. A model is
installed only after its expanded size and SHA-256 match. Some languages share a model. Removing it affects every language in that pack. Removing the last pack deletes VAD too.

After installation, disconnect the network and try **Live** or **After
recording**. Both use 16 kHz mono audio and the linked TinyASR Rust library.
The native channel acknowledges each 100 ms packet before the next one.
On stop, the recognizer finalizes the remaining speech. The file mode
feeds the same decoder from the finished WAV. Tap the saved recording
action to compare transcriptions without speaking again. A new recording
clears the comparison. Total time in live mode includes speaking time.

Engine and model source: [TinyASR](https://github.com/dkaraush/tinyasr/tree/388ffb2eb7d3ba39d9c6b39272f2d6a47b1dc454).
The source-only snapshot and Apache-2.0 license live under `native/vendor/tinyasr`.

### Cloud

Select **Cloud**, choose OpenAI, Qwen (DashScope Beijing), or DeepSeek and enter
your own API key. Speech Lab sends the key and audio from your device directly
to the selected provider over HTTPS or WSS. LingXia does not collect or save
the key. Use a limited demo key on a trusted device. Switching providers or
leaving Cloud clears the input. No pairing or desktop relay is required.

**Live** sends speech as you record. **After recording** sends the WAV
when capture finishes. Explicitly sending a saved clip uses file mode.
Each call shares audio with the selected provider and may incur charges.
OpenAI live uses 24 kHz, Qwen live uses 16 kHz, and DeepSeek accepts files
only. Use a 16 kHz clip to compare all four engines. A failed request leaves the local recording available.

### Recorder

Select **Recorder** to record at 16 or 24 kHz and play the clip back. Nothing leaves
the device. Streaming microphone input over `lx.network.webSocket` is shown by
**Cloud** live transcription and covered by the conformance tests.

### Device checks

Repeat at 16 and 24 kHz on Android, iOS, HarmonyOS, macOS and Windows in the
showcase host. Test the standalone recorder separately in the Runner. Record a phrase, stop and play it back. Listen for both
ends of the phrase.

- Cancel, then start again immediately. Only a completed clip should play.
- Deny permission, then allow it. Check the microphone indicator goes away
  on stop, app hide and lock. Verify the retained audio after an interruption.
- Disconnect a Bluetooth headset mid-phrase. Check that input switches or
  capture ends with the recorded portion still playable.
