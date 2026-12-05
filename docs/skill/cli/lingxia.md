# `lingxia` CLI

The project lifecycle: scaffold, start dev sessions, build, package. Driving a
running session is [`lxdev`](./lxdev.md); signing, publishing, and stores are
in [Distribution](./distribution.md).

## `--help` is the source of truth

This file teaches what each command is for. It lists no flags, defaults, or
value enums; the installed binary's `--help` is exhaustive and current.

```bash
lingxia --help               # the command list + global flags
lingxia <cmd> --help         # exact flags, defaults, and which are required
lingxia <cmd> <sub> --help   # e.g. lingxia auth login apple --help
```

Platforms: `android`, `ios`, `macos`, `harmony`, `windows`.

## `lingxia new`

Scaffold a project, interactively or scripted:

```bash
lingxia new my-lxapp -t lxapp -y                                   # standalone lxapp
lingxia new my-plugin -t lxplugin -y                               # standalone lxplugin
lingxia new my-app -t native-app -p macos,windows --package-id com.example.myapp -y
lingxia new my-terminal -t native-app --main terminal --control native -y
lingxia new my-browser -t native-app -p windows --main browser --control lxapp -y
lingxia new . -t lxapp -y                                          # in the current directory
```

- `lingxia new .` scaffolds into the current directory, which must be empty
  or a fresh repository.
- An lxapp's pages are a GPU View unless you pick React or HTML at the prompt;
  `-y` takes the GPU View.

- `--main lxapp|terminal|browser` picks a host's main experience (default
  `lxapp`); `--control lxapp|native` picks where host control lives. Terminal
  and browser mains are macOS/Windows and default to native control. Both flags
  are host-only, and native control with an lxapp main is rejected.
- `--template <name>` scaffolds an lxapp from an installed template provider;
  arguments after `--` go to the template:

```bash
lingxia new my-lxapp --template acme-starter --yes -- --preset dashboard
```

## `lingxia template`

`add <git-url|local-repo>`, `list`, `update [name]`, `remove <name>` manage
template providers: repositories with a `lingxia-template.json` manifest that
may ship project files, CLI commands, and skills. Re-running `add` updates.

### Projects from a template

A templated project tracks `.lingxia/template.json` (the template's `name` and
`source`); commit it, but no other `.lingxia/` content. Building needs no
template: only `lingxia dev` does, for the template's `companion`, and fails
naming `lingxia template add <source>` when it is missing.

### Build preparation

A `lingxia:prepare` script in the lxapp's `package.json` generates build
inputs. `lingxia build` runs it before dependency installation on every source
build, and `lingxia dev` once at start; failure stops the build.

### Template lifecycles

`create` and `companion` in `lingxia-template.json` are
`{ "command": "<path in the template>", "args": [...] }`, run from the lxapp
directory with `LINGXIA_TEMPLATE_ROOT` set (`.js`/`.mjs`/`.cjs` through `node`).
`companion` runs for the dev session and must keep generated inputs current:
dev rebuilds never rerun `lingxia:prepare`.

### Template host

`"host": { "theme": "<path>" }` in `lingxia-template.json` is the host's theme
under `lingxia dev`, for apps without a `theme.json`. Builds ignore it.

## `lingxia dev`

Starts a dev session. In a host project it builds, installs, launches, and
opens the dev websocket `lxdev` connects to; in an lxapp it launches the
LingXia Runner (macOS/Windows).

```bash
lingxia dev                                # this project
lingxia dev ../my-lxapp                    # Runner target elsewhere; state stays here
lingxia dev <http(s)://url> --headless --background
lingxia dev -p runner                      # the Runner explicitly
lingxia dev --background --mock all        # answer from mocks/ (CI against mocks)
lingxia dev --env prod                     # Runner against the prod server
```

`--env` selects the Runner cloud server saved by
`lingxia auth login lingxia --server` for that env (default `dev`).

Device, orientation, appearance, and display language of a running Runner:
[`lxdev device`](./lxdev.md#lxdev-device).

- **Takeover.** Re-running for the same platform stops that project's session
  and starts fresh. Different platforms run side by side.
- **Watch and reload.** [Auto-reload](./dev-reload.md).
- **Background.** `--background` returns once the session it started is
  ready (`--json` prints it); parallel starts of the same project (one per
  platform) each wait for their own. On failure or no readiness within 30 minutes it stops what it
  started, prints the log tail, and exits non-zero. On macOS the app opens behind the front app
  without taking focus. Only a launch activates the app: later opens, reloads,
  device changes and automation leave its window where it is.
- **Names.** `--name NAME` gives a stable alias for `lxdev --session` and
  `lingxia dev stop`.
- **Mocks.** `--mock all|none` answers the session from `mocks/` handlers or
  the real backend from its first request, replacing `mocks/config.json`;
  the ready output prints the selection. [Mocks](../lxapp/mock.md).
- **Env.** `--env dev|prod` (default `dev`) also reaches the template's
  dev companion. A Worker template runs its local Worker only in `dev`;
  with `--env prod` none starts and Functions call the deployed `prod`
  Worker. `--mock all` needs `--env dev`.
- **Stop.** `lingxia dev stop [SESSION]` ends a session (exit 0 when none).
  `lxdev sessions` lists live ones.
- **Compatibility.** `dev`, `build`, and `lxdev test` build any project from
  the oldest supported line (0.25) up to this CLI's line. Each lxapp's `@lingxia/*`
  packages follow that lxapp's `minRuntime`; a host's SDK pins must agree and
  sit in the same window, and no embedded lxapp may be newer than the host.
  A live session must speak a dev protocol this tool still speaks. The message
  names the fix; `lingxia doctor --project` prints the window and the pins.
  If a check misreads the project, `LINGXIA_SKIP_COMPAT=1` turns it into a
  warning; the session handshake still refuses an unknown protocol.
- **Home lxapp.** Inside a host app whose `homeAppId` is this lxapp, the Runner
  draws no capsule on it, as the host does; other lxapps it opens keep theirs.
- **Installed app.** On a phone, `--installed` skips the native build and install, launches the
  app already there, and reloads its lxapps from this tree; `--no-launch` also waits for someone to
  open it. It refuses an app that is missing or whose View cannot render the lxapps' GPU pages.
- **Devices.** Android and Harmony get reverse port forwarding. iOS devices
  connect over the LAN, so the device must reach the Mac; set
  `LINGXIA_DEV_HOST` to override the detected address.
- **Remote machines.** Run `lingxia dev` and `lxdev` on the same machine (over
  SSH if needed). On Windows over SSH the same account must be signed in to
  the desktop; use `--background`.

## `lingxia build`

`--env dev|prod` picks the host environment (package-id suffix, server);
`--release` picks the compiler profile. They are independent:
`lingxia build --env prod --release` is shippable. See
[Environment](../app/project.md#environment).

`build` can also sign and package per platform (iOS IPA, macOS DMG, Windows
MSIX, Android APK or AAB), build only the native library, reuse native
binaries, add native features or a provider crate, and pick Android ABIs or
macOS arch. It generates the [native client](../native/development.md#generated-native-client)
and enforces the [View/Logic boundary](../lxapp/guide.md#build).
Signing setup: [Distribution](./distribution.md#app-signing).
An lxapp with a root `tsconfig.json` is type-checked (`tsc -b`) and fails the build on errors;
`--no-typecheck` skips it. `lingxia dev` prints type errors as you save, without holding the reload.

### iOS Packet Tunnel extensions

`ios/PacketTunnel/Info.plist` opts in. Provide a SwiftPM executable
product/target named `PacketTunnel`; the CLI embeds it as
`PlugIns/PacketTunnel.appex` with bundle id `<app bundle id>.PacketTunnel`.
Extension entitlements go in `ios/PacketTunnel/PacketTunnel.entitlements`.
Device builds need the Network Extension capability and provisioning for app
and extension.

## `lingxia check`

Lists every problem in an lxapp in one run without building it: type errors, View authoring
problems such as `VIEW_LX`, Logic page rules and the tsconfig wiring, as `file:line:col: CODE: message`.
It drives the project's own TypeScript and needs the version `lingxia new` puts in `package.json`;
with another it stops and prints the `npm i -D typescript@…` to run. Each catalogue's untranslated keys
show as a count and the first few. In a host project it also flags an iOS app without
`LingxiaAppDelegate` when `appLinks` is set.

## `lingxia i18n add <tag>`

Declares a language in `lxapp.json` and writes an empty `i18n/<tag>.json`; `lingxia dev` shows the
source text for each key until it is translated.

## `lingxia theme`

`new <id> [--seed <colour>] [--extends <id>] [-o <file>]` writes `theme.json` (a host theme: `-o themes/<id>.json`); `check [file]` runs the build's
contrast checks in every look and names the nearest passing value for each miss; `preview` runs the lxapp
in the Runner and steps through light, dark and both high-contrast looks by key; `tokens [--names <map>]`
writes `theme/tokens.css` for Web pages and editor completion.

## `lingxia clean`

Removes generated artifacts (host outputs and platform build directories, or
an lxapp's `dist/`, `node_modules/`, and caches). Use it when a `lingxia.yaml`
change seems ignored after a rebuild.

## `lingxia package`

A release build (`--env prod` by default) staged for delivery under
`dist/<platform>/`: Android APK or AAB, iOS IPA, HarmonyOS `.app`/`.hap`,
macOS update zip, Windows installers.

```bash
lingxia package -p windows                         # NSIS + update ZIP
lingxia package -p windows --format nsis,portable,zip
lingxia package -p windows --format msix             # OS-managed distribution
lingxia package -p windows --format msix --self-signed  # local MSIX testing
```

Windows needs NSIS 3 (or `LINGXIA_MAKENSIS`) for Setup, the Windows SDK for
MSIX. Build every direct format you ship in one run; `*-windows.zip` is the
update payload for `lingxia publish` (MSIX-only builds have none). More:
[Windows](./distribution.md#windows).

## Devices: `lingxia device`

- `lingxia device list [--json]` lists devices; pass the id when more than one is connected.
- `lingxia device install` installs onto an Android, iOS, or HarmonyOS device: the
  latest build, an `.apk`/`.ipa`/`.hap`, an iOS `.app` bundle, a HarmonyOS
  AppGallery `.app`, or a `lingxia package` `dist/<platform>` directory. iOS and
  HarmonyOS sign a copy for the device; a HarmonyOS `.app` installs the HAPs it
  carries.
- `lingxia device uninstall` removes the app (id from `lingxia.yaml` by default).
- `lingxia device launch` starts it; `--restart` stops a running instance first (Android, iOS, Windows).

## `lingxia icon`

Generates app icons from one full-bleed source image, or converts to a
standalone `.ico`/`.png`. For Android/Harmony layered icons, keep the
background colour matched to the source, or pass a transparent foreground.

## `lingxia doctor`

```bash
lingxia doctor
lingxia doctor --platform harmony
lingxia doctor --project   # build window vs this project's pins
```

## `lingxia api`

Look up the Logic API instead of reading `logic.d.ts`: `lingxia api lx.network.download`
(signature, options, errors), `lingxia api lx.network` (its members), a type name, or words.

## `lingxia ui`

Look up a UI part before composing one: `lingxia ui search date range` lists parts by what the
user sees (name, import, summary); `lingxia ui info Button` prints its import, props with their
allowed values, and the path of its doc. It reads the catalogues of the project's direct npm dependencies
(`lingxia.catalog` in their package.json). Exit 1 means nothing matched, 2 that no dependency
declares a catalogue; `--json` for tools.

## `lingxia skill install`

Writes the skill to `~/.agents/skills/lingxia/`; with Claude Code installed,
`~/.claude/skills/lingxia/` links to it. The installers and `lingxia new` write
it too (`lingxia upgrade` prompts you to run `lingxia skill install`); every
other `lingxia` command keeps an existing copy in step and never creates
`~/.agents/skills`. A copy you linked, copied in by hand, or
edited is kept and reported; `--force` replaces it. A stale `AGENTS.md`
pointer is reported with its replacement block (only `lingxia new` writes the
pointer).

Inside a project it also installs the skills its direct npm dependencies offer
(`lingxia.skill`, such as Liuli's) into `.agents/skills/<name>/`, kept out of
git; `lingxia new` and `lingxia dev` do the same, other commands refresh copies
already there, and those automatic runs write nothing when `CI` is set.

## `lingxia upgrade`

Updates the CLI, `lxdev`, and the Runner. Inside a project it then moves the
project's LingXia pins (npm, crates, platform SDKs, `lxapp.json` `minRuntime`)
to the CLI's major.minor line, after a prompt.

- `--yes` applies without prompting; non-interactive runs need it.
- `--check` reports drift without writing.
- Exit 10 means something is still behind; re-run `lingxia upgrade`.
- Host code a new line retired (`native/build.rs`, `native/src/lib.rs`, Android settings) is
  listed, not rewritten; `lingxia build` refuses the host until it is changed.

## `lingxia pin`

`lingxia.lock` pins the LingXia commit a project's native code builds against.
Change it only with `lingxia pin <ref>` (or `<path>` for a local checkout; never
edit the `# lingxia.lock` block). `lingxia upgrade` drops the pin once a release
contains it. In a fresh clone, run a `lingxia build` once before plain `cargo`.

## Environment variables

| Variable | Used by | Description |
|----------|---------|-------------|
| `ANDROID_SDK_ROOT` | android | Android SDK root path |
| `ANDROID_NDK_ROOT` | android | Android NDK path (e.g. `$ANDROID_SDK_ROOT/ndk/<version>`) |
| `OHOS_NDK_HOME` | harmony | Harmony command-line tools SDK path |
| `JAVA_HOME` | android | Java JDK path |

`lingxia doctor --platform <p>` shows what is missing. Credential and signing
variables are in [Distribution](./distribution.md).
