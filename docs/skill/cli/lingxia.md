# `lingxia` CLI

The project lifecycle: scaffold, start dev sessions, build, package. Driving a
running session is [`lxdev`](./lxdev.md); signing, publishing, and stores are
in [Distribution](./distribution.md).

`lingxia --help`, `lingxia <cmd> --help` and `lingxia <cmd> <sub> --help` are
exhaustive and current: every command, flag, default and value. This file holds
only what they do not say. Platforms: `android`, `ios`, `macos`, `harmony`,
`windows`.

## `lingxia new`

```bash
lingxia new my-lxapp -t lxapp -y                                   # standalone lxapp
lingxia new my-app -t native-app -p macos,windows --package-id com.example.myapp -y
lingxia new my-terminal -t native-app --main terminal --control native -y
```

- `lingxia new .` needs an empty directory or a fresh repository.
- An lxapp's pages are View pages unless you pick React or HTML at the prompt
  or with `--framework react|html`; `-y` takes View pages.
  A View lxapp uses `@liulidesign/core` components and text from `i18n/en.json`.
- A new lxapp follows the app's theme. Run `lingxia theme new` in the lxapp for its own colors.
- `--no-app-service` scaffolds a host whose lxapp has no JS Logic.
- `--main terminal|browser` is macOS/Windows only and defaults to native
  control; native control with an lxapp main is rejected.
- `--template <name> -- <args>` scaffolds from an installed template provider,
  passing what follows `--` to it.

## `lingxia template`

Template providers are Git repositories with a `lingxia-template.json` manifest
that may ship project files, CLI commands and skills; `add` again updates one.

### Projects from a template

A templated project tracks `.lingxia/template.json` (the template's `name` and
`source`); commit it, but no other `.lingxia/` content. Building needs no
template: only `lingxia dev` does, for the template's `companion`, and fails
naming `lingxia template add <source>` when it is missing.

### Build preparation

A `lingxia:prepare` script in the lxapp's `package.json` generates build
inputs. `lingxia build` runs it before dependency installation on every source
build, and `lingxia dev` once at start; failure stops the build.

Then each lxapp the build compiles gets `npm install` (`npm ci` with `--release`) in its
folder, or its npm workspace, when `node_modules` is missing or older than the lockfile;
one error lists every folder whose install failed. Where `pnpm-lock.yaml` is the nearest
lockfile it is `pnpm install` (`--frozen-lockfile`). Yarn PnP is not supported.

### Template lifecycles

`create` and `companion` in `lingxia-template.json` are
`{ "command": "<path in the template>", "args": [...] }`, run from the lxapp
directory with `LINGXIA_TEMPLATE_ROOT` set (`.js`/`.mjs`/`.cjs` through `node`).
`companion` runs for the dev session and must keep generated inputs current:
dev rebuilds never rerun `lingxia:prepare`.

### Template host

`"host": { "theme": "<path>" }` in `lingxia-template.json` names the host's
[theme](../lxapp/view/theme.md) in the installed template. `lingxia dev` and
`lingxia theme preview` watch it. Builds ignore it.

## `lingxia dev`

In a host project it builds, installs, launches, and opens the dev websocket
`lxdev` connects to; in an lxapp it launches the LingXia Runner
(macOS/Windows). In an lxplugin it opens the plugin
[playground](../lxapp/plugins.md#developing-the-playground) in the Runner. `lingxia dev <http(s)://url> --headless --background` runs a
web page in a hidden Runner.

- **Takeover.** Re-running for the same platform stops that project's session
  and starts fresh. Different platforms run side by side.
- **Background.** `--background` returns once the session is ready, reusing a ready one started
  with the same target and flags (`--fresh` starts another); on failure it prints the log tail and exits non-zero.
- **Names.** `--name NAME` gives a stable alias for `lxdev --session` and
  `lingxia dev stop`; `lxdev status` lists live ones.
- **Mocks.** `--mock all|none`: [Mocks](../lxapp/mock.md).
- **Host theme.** `--host-theme FILE` runs the session under that host theme
  ([which applies without it](../lxapp/view/theme.md)); saving the file, or a theme it extends, applies it.
- **Env.** `--env dev|prod` (default `dev`) selects the Runner cloud server
  saved by `lingxia account login lingxia --server` and reaches the template's
  companion: a Worker template runs its local Worker only in `dev`; with
  `--env prod` Functions call the deployed `prod` Worker. `--mock all` needs
  `--env dev`.
- **Compatibility.** `dev`, `build` and `lxdev test` build any project from
  the oldest supported line up to this CLI's line. Each lxapp's
  `@lingxia/*` packages follow its `minRuntime`, and Liuli must be a release made
  for the installed `@lingxia/view`; a host's SDK pins must agree,
  and no embedded lxapp may be newer than the host. The message names the fix;
  `lingxia doctor --project` prints the window and the pins.
- **Control app.** The Runner draws no capsule on a host's `controlAppId` lxapp, as
  the host does.
- **Build on one machine, run on another** (Android, iOS, HarmonyOS).
  `lingxia dev -p android --build-only` builds a dev host without a device and prints its path.
  Install it on the phone, then run `lingxia dev -p android --no-build` in the same project where the
  phone is: it skips the native build and pushes the current lxapps. Build again only
  for host code. A desktop app has neither flag: run `lingxia dev` on the machine that shows it.
- **Devices.** USB devices connect automatically; wireless devices show a 6-digit PIN when
  tapping `PAIR` in the app (`lingxia dev pair [-p <platform>]` pairs explicitly;
  `lingxia dev devices [--unpair <device>]` lists or revokes; `--background` exits with code 12
  if unpaired). Set `LINGXIA_DEV_HOST` when LAN discovery is blocked.
- **Remote machines.** Run `lingxia dev` and `lxdev` on the same machine (over
  SSH if needed). On Windows over SSH the same account must be signed in to
  the desktop; use `--background`.

Saving and mobile push: [Auto-reload](./dev-reload.md). The Runner's
device, appearance and language: [`lxdev simulate`](./lxdev.md#lxdev-simulate).

## `lingxia build`

Makes the app to ship or hand over, without the dev websocket. To drive it with `lxdev`, use
[`lingxia dev`](#lingxia-dev).

`--env dev|prod` picks the host environment (package-id suffix, server);
`--release` picks the compiler profile. They are independent:
`lingxia build --env prod --release` is shippable
([Environment](../app/project.md#environment)). A build generates the
[native client](../native/development.md#generated-native-client), enforces
the [View/Logic boundary](../lxapp/guide.md#build), and type-checks an lxapp
with a root `tsconfig.json`; `lingxia dev` prints type errors as you save
without holding the reload, and View pages show them in a banner: click it to copy
every error. Automation and accessibility read it as a button whose value is the report.
Signing: [Distribution](./distribution.md#app-signing).

## `lingxia check`

Type-checks an lxapp, builds it as `build --release` does without keeping the
output, and lists the problems of both, those in your source as
`file:line:col: CODE: message`. It drives the project's own TypeScript at the
version `lingxia new` put in `package.json`, and with another stops, printing
the `npm i -D typescript@…` to run. It also counts each catalogue's
untranslated keys, and in a host project flags an iOS app without
`LingxiaAppDelegate` when `appLinks` is set.

## `lingxia gen`

`lingxia gen types` writes what a build derives into `.lingxia/` (theme tokens,
page types, native clients) without building: for a fresh checkout or CI type-checking.
A scaffold's `prepare` script runs it on `npm install`.

## `lingxia theme`

- `lingxia theme new [FILE] --accent '#2563eb'` writes `theme.json` in an lxapp. For the app, name `themes/<id>.json`.
- `lingxia theme check [FILE]` checks the lxapp's effective theme. In a host project it checks every theme in `themes/`
  and each `theme.json` in a local lxapp listed in `resources.bundles`.
  It gives each problem's line and fix and shows how each color written once fits both looks.
- `check` and `dev` name each bundled lxapp whose own theme replaces the app's on its pages.
- `lingxia theme preview [FILE]` opens a live sample in the macOS or Windows Runner. Without FILE it shows
  the app or lxapp theme here, a plugin's or lone `theme.json`, or LingXia's own. Pick a phone for the narrow layout.
  Only the app's window uses `shell`. Use `lingxia dev` for your pages.
- Press 1–4 to choose a look, Space or Enter to cycle, q to quit. Add `--shots DIR` to write `light.png`, `dark.png`,
  `high-contrast-light.png` and `high-contrast-dark.png` and exit without terminal input.

## `lingxia clean`

Removes generated artifacts. Use it when a `lingxia.yaml` change seems ignored
after a rebuild. `node_modules` stay unless `--deps` is given.

## `lingxia package`

A release build (`--env prod` by default) staged under `dist/<platform>/`.
Windows Setup needs NSIS 3 (or `LINGXIA_MAKENSIS`), MSIX the Windows SDK.
Build every direct Windows format you ship in one run: `*-windows.zip` is the
update payload for `lingxia publish` (MSIX-only builds have none).
[Windows](./distribution.md#windows).

## `lingxia device`

`install` takes the latest build, an `.apk`/`.ipa`/`.hap`, an iOS `.app`, a
HarmonyOS AppGallery `.app` (it installs the HAPs inside), or a `lingxia package`
`dist/<platform>` directory; iOS and HarmonyOS sign a copy for the device.
`launch --restart` works on Android, iOS and Windows.

## `lingxia icon`

One full-bleed source image. For Android/Harmony layered icons keep the
background colour matched to the source, or pass a transparent `--foreground`.

## `lingxia api` and `lingxia ui`

`lingxia api lx.network.download` (or a namespace, type, View element, prop
such as `textarea.maxLength`, hook, `VIEW_*` code, style key, or words) looks up
the Logic and View APIs instead of reading `.d.ts` files. `lingxia ui search date range`
finds a UI part by what the user sees, and `lingxia ui info Button` prints its
import, props and doc path, from the catalogues of the project's direct npm
dependencies.

`lingxia ui scaffold settings prefs` writes a whole View page from a pattern
(`lingxia ui patterns` lists them):
`pages/prefs/` View and Logic, a `tests/pages/` device spec, a `tests/logic/` Node test, its keys (prefixed
`prefs.`) in the source catalogue. It refuses,
writing nothing, when any of these exists; other languages' catalogues are left
to translate (`lingxia check` lists the keys). A pattern needing another Liuli
package adds it to `package.json`: run `npm install`.

## `lingxia skill install`

Writes the skill to `~/.agents/skills/lingxia/`; with Claude Code installed,
`~/.claude/skills/lingxia/` links to it. `lingxia new` and the installers write
it too, and other commands keep an existing copy in step. A copy you linked,
copied in by hand or edited is kept and reported; `--force` replaces it.
Inside a project it also installs the skills its direct npm dependencies offer
(Liuli's, for one) into `.agents/skills/<name>/`, kept out of git; automatic
runs write nothing when `CI` is set.

## The CLI a project builds with

`.lingxia-version` (written by `lingxia new`, nearest one up from the working
directory) names a line (`0.33`) or an exact release (`0.33.2`). Any other
`lingxia` or `lxdev` runs that one instead, installed under
`~/.lingxia/cli/versions/` on first use. Commit the file; to move the project,
run `lingxia upgrade` in it, not an edit. A checkout build of the CLI ignores it.
The CLI updates itself only to patches of its own line. Which CLI runs follows
the working directory only: a command pointed at another project's directory
that pins another line is refused; run it from there. In a pinned project the
skill of the CLI running there is kept in `.agents/skills/lingxia` (git-ignored).

## `lingxia upgrade`

Updates the CLI, `lxdev` and the Runner to the newest release, then, inside a
project, moves its LingXia pins (npm, crates, platform SDKs, `minRuntime`,
`.lingxia-version`) to the CLI's major.minor line, and the Liuli packages it names to theirs,
after a prompt. Exit 10 means something is still behind:
re-run. Host code a new line retired is listed, not rewritten, and
`lingxia build` refuses the host until it is changed.

## `lingxia pin`

`lingxia.lock` pins the LingXia commit a project's native code builds against.
Change it only with `lingxia pin <ref|path>`, never by editing the
`# lingxia.lock` block. `lingxia upgrade` drops the pin once a release contains
it. In a fresh clone, run a `lingxia build` once before plain `cargo`.

## Environment variables

| Variable | Used by | Description |
|----------|---------|-------------|
| `ANDROID_SDK_ROOT` | android | Android SDK root path |
| `ANDROID_NDK_ROOT` | android | Android NDK path (e.g. `$ANDROID_SDK_ROOT/ndk/<version>`) |
| `OHOS_NDK_HOME` | harmony | Harmony command-line tools SDK path |
| `JAVA_HOME` | android | Java JDK path |

`lingxia doctor --platform <p>` shows what is missing. Credential and signing
variables are in [Distribution](./distribution.md).
