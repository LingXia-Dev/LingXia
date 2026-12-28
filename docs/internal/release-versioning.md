# Release versioning & npm tiers

The Rust workspace version is the base-library version shared by the native
runtime, SDKs, and embedded JS runtime assets. The CLI has an explicit package
version so it can ship hotfixes against an unchanged base.

Invariants:

- Runtime requirements use major.minor. Application and plugin releases use
  all three numeric components, with no prefixes, leading zeroes or suffixes.
- Keep each line's View contract fixed across patches. A new SDK line must
  keep a reader for every supported published line, even across a major bump.
  `scripts/release/verify-view-contract.mjs` checks both rules before the
  version PR and again before tagging. The current baseline is 0.40.
- Everything except the CLI and Runner moves together at the workspace
  version; the CLI may run ahead on patches within the base line.
- A host never runs a package built for a newer line than its own, and the CLI
  never builds for a line it cannot target.

## Components

| Family | Where | Version |
|---|---|---|
| Rust crates and `lxdev` | crates.io / GitHub Release | workspace version |
| SDK (Apple/Android/Harmony) | GitHub Release | workspace version |
| CLI and Runner | GitHub Release | CLI package version |
| npm packages | npm registry | two compatibility tiers below |

## npm compatibility

### Tier 1 — base runtime

`@lingxia/webview` (which carries the bridge) and `@lingxia/logic` release at the
workspace version with the Rust crates and SDKs.

- The CLI embeds the bridge runtime built from `@lingxia/webview`. Its build rejects
  a package version that differs from `package.metadata.lingxia.bridge-version`.
- Types are not embedded. `lingxia new` uses `~M.m.0` to resolve the latest
  published patch on the base runtime's line.
- The View compiler is not embedded either: the CLI runs the engine the
  project's `@lingxia/view` ships, and serves the `ENGINE_ABI` of every line in
  its build window ([view-authoring.md](view-authoring.md#compiler-hosts)).
- Bridge and native `lingxia-lxapp` must share the [wire contract](bridge-protocol.md)
  (`v: 2`); both release with the base runtime.

### Tier 2 — framework libraries

The libraries an lxapp builds with: `@lingxia/webview` (bundled into pages),
`@lingxia/logic` (what Logic imports) and `@lingxia/test` (lxapp tests). Their
major.minor must match the base runtime; patches may differ.

Published internal `@lingxia/*` dependencies use `~M.m.P`, floored at the
published patch. Scaffolds use `~M.m.0`, allowing packages ahead of or behind
the base patch to resolve on the same minor line. The release scripts
version all npm packages together; there is no `npm:<package>` component.

Liuli (`@liulidesign/core`, `charts`, `jinshu`) is not in that set: it releases
on its own line through its own workflow and peers `@lingxia/*` on one minor line
(`>=0.40.0 <0.41.0`), the View contract's, so each LingXia minor needs a Liuli
release that moves that peer range. The CLI scaffolds the Liuli line it was built
with; an installed Liuli whose peer range excludes the installed `@lingxia/view`
is an error in `check`, `build`, `dev` and `doctor --project`, unless either is a
linked checkout. The `minRuntime` rule below covers `@lingxia/*` only.

Liuli is released by hand, and no workspace release waits for it. The release PR of a new
minor also moves Liuli's version and peer ranges: `version.sh` leaves them, the CLI bakes in
the Liuli line of its own tree, and a CLI test fails on that PR until the ranges admit the new
minor. Move them there, not before: on the old line the same test refuses the new range. Then
publish in this order: component `npm` (the `@lingxia/view` that Liuli peers on), the Liuli
workflow, then `all`, which skips what npm already has. `all` alone publishes the CLI before
npm and Liuli; until both are there, `lingxia new` and `lingxia upgrade` write ranges npm has
no version for.

## `minRuntime` is a build target

The SDK compares its own Runtime line to the package floor. A newer
requirement yields `hostUpgradeRequired`. The service can raise its
advertised requirement. Only the archive identifies its format. The same
package checks run on activation and open, including offline and bundled
launches. A declared line below `lingxia_update::OLDEST_READABLE_PACKAGE_LINE`
yields `appIncompatible`. A missing legacy floor still requires a readable
manifest, available engines, compatible page modules and linked extensions.

The CLI builds for `[BUILD_TARGET_FLOOR, CLI base line]`. Moving this floor
does not retire an SDK reader. Keep host SDK pins aligned and each bundled
target at or below that host. Resolve `@lingxia/*` on the package target line
and check Liuli's View peer range. An omitted plugin floor defaults to the
CLI base line at patch zero. Check effective targets and dependency versions
with `lingxia doctor --project --json`.

A newer reader helps old pages run on new hosts. Publishing to an old line
also requires output its oldest supported host can open. In particular,
the 0.40.0 SDK expects View 7/3a5ef554981e0803. A checkout emitting a different
contract must use the published 0.40 View compiler for that target or ship a
new SDK line and target it. Do not relabel the newer output as 0.40.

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

The project half compares major.minor only. Applying a newer line updates:

- `@lingxia/*` npm ranges, and those of the `@liulidesign/*` packages the project
  names, to the Liuli line the CLI scaffolds, then runs `npm install`;
- each `lxapp.json` `minRuntime` to `M.m.0`, adding it when missing and never lowering it;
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
