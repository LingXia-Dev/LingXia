# Release versioning

For our compatibility goals, SDK support boundaries and version comparison
rules, start with [Runtime compatibility](runtime-compatibility.md).
This document covers what ships together and how to publish it.

The Rust workspace version is the base-library version shared by the native
runtime, SDKs, and embedded JS runtime assets. The CLI has an explicit package
version so it can ship hotfixes against an unchanged base.

## Components

| Family | Where | Version |
|---|---|---|
| Rust crates and `lxdev` | crates.io / GitHub Release | workspace version |
| SDK (Apple/Android/Harmony) | GitHub Release | workspace version |
| CLI and Runner | GitHub Release | CLI package version |
| npm packages | npm registry | see npm compatibility below |

## npm compatibility

### LingXia packages

The workspace versions `@lingxia/view`, `@lingxia/webview`, `@lingxia/logic`
and `@lingxia/test` together. Projects resolve packages on their target
major.minor line. Patches may differ.

- The CLI embeds the bridge runtime built from `@lingxia/webview`. Its build rejects
  a package version that differs from `package.metadata.lingxia.bridge-version`.
- `@lingxia/view` is the compiler, the TS declarations and the Node tests. The SDK
  run publishes it, as the last step of the job that fills the GitHub Release, and
  attaches the same file there as `lingxia-view-X.Y.Z.tgz` for a registry that lacks
  it. npm has no 0.41 of it: that line installs the file of its SDK release.
- The project's View follows `minRuntime`, not the CLI. A version between the two is
  no risk to a host: a release build takes the host's runtime, the contract and
  exports of a line are frozen (`verify-view-contract.mjs`), and a host refuses
  every other contract.
- The View compiler is not embedded either: the CLI runs the engine the
  project's `@lingxia/view` ships, and serves the `ENGINE_ABI` of every line in
  its build window ([view-authoring.md](view-authoring.md#compiler-hosts)).
- Bridge and native `lingxia-lxapp` must share the [wire contract](bridge-protocol.md)
  (`v: 2`); both release with the base runtime.

Published internal `@lingxia/*` dependencies use `~M.m.P`, floored at the
published patch. Scaffolds use `~M.m.0`, allowing packages ahead of or behind
the base patch to resolve on the same minor line. The release scripts
version all npm packages together; there is no `npm:<package>` component.

`latest` is the highest stable version. A patch of an older line is published
under `release-M.m`, a prerelease under its first identifier
(`scripts/release/npm-archive.mjs`). A 0.41 patch first takes the commit "ci(release): publish
@lingxia/view to npm with the SDK from 0.42", before its version PR: the executors run the tag's scripts.

npm accepts a package only from the workflow named as its trusted publisher:
`sdk-release.yml` for View, `liuli-release.yml` for Liuli, `npm-release.yml` for the
others. A new package needs one before its first release.

If the SDK run fails at npm, use "Re-run failed jobs" on it. A new run of a version
that npm has attaches npm's file, and stops if the tag packs other contents.

### Liuli

Liuli (`@liulidesign/core`, `charts`, `jinshu`, `huaping`) releases independently.
Its peer range must admit the project's View version. A new SDK line needs
a corresponding Liuli release when the current range excludes it. The CLI
checks published peers during project validation. Linked checkouts bypass
that check.

Liuli is released by hand, and no workspace release waits for it. The release PR of a new
minor also moves Liuli's version and peer ranges: `version.sh` leaves them, the CLI bakes in
the Liuli line of its own tree, and a CLI test fails on that PR until the ranges admit the new
minor. Move them there, not before: on the old line the same test refuses the new range.
The same PR adds the line to `LIULI_LINES` (`compat.rs`), which names the Liuli of each
buildable line in error messages, and the range in the README of `core`. For a new line,
publish the crates, npm dependencies and SDK, then Liuli, then the CLI. The
`all` workflow leaves Liuli to its independent release. Before the CLI tag,
the workflow installs the scaffold's View and Liuli in a clean project. The Liuli
release waits for the first View and Logic its peer ranges name. If Liuli is pending, publish it and retry `component=cli`.

## `minRuntime` is a build target

Use the [build and launch rules](runtime-compatibility.md#build-and-launch-decisions)
when changing CLI output. A patch must preserve its line's View contract.
When retiring a line, raise the relevant floor in the release PR and document
which packages need rebuilding. Keep both floors at or below the new SDK line.

The CLI embeds its own View contract at build time. When moving to a new
line, record the previous line’s first published `ABI/hash` in the
[`view-lines.json` history](../../tools/lingxia-cli/src/commands/publish/view-lines.json)
if it remains supported. Keep its [reader](view-authoring.md#module-compatibility).
For a supported 0.41+ contract that differs from the new one, copy the newest
released patch of the newest line sharing it from `src/engine/sdk-runtime.js`
to `src/engine/sdk-runtimes/<abi>-<hash>.js` in `lingxia-view`. Bump `viewAbi`
for incompatible JS changes or new required exports even when the native
schema is unchanged. The release gate checks the retained bytes and checks
the JS export list for an unchanged contract. Preserve the behavior and
signatures of those exports in patch releases.
Move `oldest` only when retiring a line. Fetch release tags and run
`node scripts/release/verify-view-contract.mjs X.Y.Z` before release.

A change to CLI-generated output that a host line inside the window cannot read
must either emit the old form for that `minRuntime` or raise the CLI's
build-target floor in the same change and say so in the release notes. CLI-
generated output: dist `lxapp.json`, injected page HTML, Logic bundle wrapper and
registration calls, package layout. View entry scaffolds count too: they import
`@lingxia/*` subpaths, so a new import ties the build to that npm line.

## Release commands

The release versioning script and the prepare-release workflow
accept `all` or `cli`:

- `--component all X` sets the workspace, CLI/Runner, npm packages, and embedded
  component metadata to **X**. It does not automatically increment the CLI patch.
  npm publishing skips versions already present in the registry.
- `--component cli Y` sets only the CLI/Runner version and refreshes `Cargo.lock`.
  The workspace, SDKs, npm packages, and embedded component metadata stay unchanged.
  Use this for CLI hotfixes on the base runtime's major.minor line.

For example, a CLI hotfix `0.20.1` can still embed base assets `0.20.0`.
When publishing its CLI release, pass `0.20.1` from
`tools/lingxia-cli/Cargo.toml`, rather than the workspace version.

CLI metadata pins embedded or downloaded assets (`bridge`,
`rust-crate`, `sdk`). App npm packages
resolve via `~M.m.0`; Cargo dependencies use `~M.m.P`, floored at the base patch
so they cannot resolve older than the paired SDK. A new minor requires a new CLI;
`lingxia new` warns when GitHub has a newer release.

The CLI installs patches of its own line on its own, once a day (never under `CI`); a newer line
only with `lingxia upgrade`, and it says once a day that one exists. A project's
`.lingxia-version` names its CLI line or release: `lingxia` and `lxdev` of
another version run that one (newest patch of the line, checked daily) from
`~/.lingxia/cli/versions/`, so raising the build-target floor never breaks a
project the global CLI moved past. A checkout build ignores the pin. Only the
working directory selects: `check <dir>` and `i18n add … <dir>` refuse a `<dir>`
pinning another line. A pinned project keeps the running CLI's skill in its
`.agents/skills/lingxia` (unless `lingxia.lock` owns it), and `lingxia upgrade`
removes pinned CLIs idle for 30 days (`.last-used`, touched on each delegation).

## Agent skill

The skill is embedded in the CLI and has no independent version or release.
`lingxia new`, `lingxia upgrade`, and `lingxia skill install` write it to
`~/.agents/skills/lingxia`, with a link under `~/.claude/skills` for Claude Code.
Other runs reconcile the copy when its content digest differs, provided a copy
or skills root exists, so a home without agent tooling is never written to;
`upgrade --cli-only` leaves the skill alone.

## `lingxia upgrade` mechanics

The project half compares major.minor for framework ranges. Applying a newer line updates

- `@lingxia/*` npm ranges, a View from an older SDK release's URL, and the ranges of the `@liulidesign/*` packages the project
  names, to the Liuli line the CLI scaffolds, then runs `npm install`;
- each app's and plugin's explicit `minRuntime` to `M.m.0` without lowering it.
  Add missing app targets. Plugins without a target inherit the CLI base line.
- managed LingXia requirements in local Cargo manifests, including support crates
  and `[workspace.dependencies]`, then runs targeted `cargo update -p ...`.
  Inline and expanded dependency tables are supported;
- Android's Gradle `lingxia.sdkVersion` and cached Maven SDK under
  `~/.lingxia/sdk/android-maven/<ver>/`;
- Apple's cached source SDK under `~/.lingxia/sdk/apple/<ver>/` and generated
  SwiftPM manifest path references. The SDK's `unsafeFlags` require a local package;
  custom manifests are left alone;
- Harmony's cached HAR under `~/.lingxia/sdk/harmony/<ver>/`.

Each platform's cache, and each project's `.lingxia/source-sdk/<platform>/`,
keeps the SDK just installed and the one used last before it; installing
removes the rest, so moving between versions or local trees does not grow it.

Framework workspace checkouts use source paths and are not re-fetched.
Skipping the project half non-interactively exits non-zero. On Windows, a CLI
that is running is renamed to `.lingxia-old-<seconds>` beside the new one, and a
later update deletes it. The new binary synchronizes its own skill copy.

## CLI and Runner release assets

The `lingxia-cli-v*` release carries CLI binaries and the development Runner
used by `lingxia dev` for standalone lxapps.

- The repo-root installer scripts install `lingxia-*` and `lxdev-*`.
- CLI release targets are macOS arm64/x64 and Windows x64. Windows 11 Arm
  uses x64 emulation; installers and self-update select the x64 assets there.
- Runner assets are fetched into `~/.lingxia/runner/<version>` as needed.
- The Windows Runner zip contains `lingxia-runner.exe` and `VERSION`.
  `lingxia dev` generates temporary host assets and passes them via `--asset-dir`.
  Product app distributions are described in [distribution](../skill/cli/distribution.md#windows).
