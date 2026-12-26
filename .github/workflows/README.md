# Workflows

## Run Windows Showcase only

Push the branch, then choose **CI → Run workflow → automation-windows** on that branch or run

```sh
gh workflow run ci.yml --ref "$(git branch --show-current)" -f focus=automation-windows
```

CI builds one Windows dev host with its embedded apps. Each shard downloads
that run's executable and assets, then starts a fresh session. A retry reuses
the same files. The two shards split tests by a stable hash of the test ID.
Workflow lint and the CI gate still run. Use `automation-full` to include macOS and the automation
type checks. Pull requests keep the automatic checks.

To select test titles or IDs by regular expression in one Windows job, add
`-f windows_grep="a first page whose View fails to load"` to the command.

## CI quality and caching

Require only `CI Success` in branch protection. It aggregates the scoped jobs,
including npm tests, Android SDK compatibility, Apple contracts, and all three
Windows suites (`lint`, `runtime`, `distribution`). The full macOS workspace
test remains advisory because of its existing environment-sensitive tests.
Workspace Clippy covers all targets on both desktop platforms. Filtered Windows
Rust tests use `scripts/ci/cargo-test-required.sh` so zero executed tests fail.
`scripts/ci/test-programs.mjs` runs every program in a crate's `tests/` folder,
on Linux and Windows; a new file needs no entry.

Pull requests restore Rust caches from `main`. A manual `automation-windows`
run also saves the Windows CLI binaries and the host's Rust dependency cache
on its branch. The test shards share the current run's host artifact and
never save Rust caches. Dev-profile builds carry `line-tables-only`
debuginfo workflow-wide to keep those archives and link times small. CLI binary caches remain fingerprinted by
source inputs, runner OS/architecture and toolchain. Resolve the CLI before SDK
resource generation, and pass its path to the bootstrap action. A cache miss
builds from the checkout. Apple bootstrap generates bindings with `cargo check`;
the consuming host build still compiles and links its actual target/profile.

Web actions install once with the workspace lockfile and use the caller's Node
version (22 by default). When comparing CI performance, separate queue time,
build/test time and cache upload time; the first run of a new Windows suite has
a cold cache. Keep every suite in `CI Success` when changing the matrix.

JavaScript actions use the Node 24 Actions runtime. Self-hosted runners must be
version 2.327.1 or newer; the `setup-node` input still selects the Node version
used by project build and test commands.

## How to release — the only two buttons you press

```text
Release / 1. Prepare Version PR          (workspace version) → review and merge
Release / 2. Publish Workspace Component (same version)      → publish all or one component
```

1. **Release / 1. Prepare Version PR** takes `component=all` or `component=cli`.
   `all` moves every Rust workspace crate, SDK, CLI/Runner, and npm package to
   one version and generates both the exhaustive `CHANGELOG.md` section and
   reviewed notes under `docs/releases/`. `cli` moves only the CLI patch line
   and the Runner that tracks it, for a fix that needs no base release, and
   writes its own reviewed notes file. Either way it opens a PR.
2. **Release / 2. Publish Workspace Component** verifies that same unified
   version on `main`, then publishes `all`, `crates`, `sdk`, `cli`, or `npm`.
   `all` remains the recommended default and runs crates → SDKs → CLIs/Runners
   → all npm packages in order. GitHub Releases use the notes committed by the
   version PR; the publish step never regenerates prose after review.

Apart from the CLI patch line, component selection controls what is published,
never its version: everything else moves together at the workspace version, and
any component can be published on its own at that version. If a publish is interrupted, rerun its original
bot-dispatched executor; humans cannot start a new real internal publish directly.

## Everything else is plumbing

| Workflow | Role |
| --- | --- |
| `CI` | Push/PR checks on `main` |
| `Release Executor / Crates (internal)` | crates.io publish dispatched by Release / 2 |
| `Release Executor / SDK (internal)` | SDK artifact upload dispatched by Release / 2 |
| `Release Executor / CLI (internal)` | CLI binaries and GitHub Release dispatched by Release / 2 |
| `Release Executor / NPM (internal)` | npm publish dispatched by Release / 2 |

## 启用 Harmony HAR CI

`Harmony SDK HAR` 需要安装了 DevEco `ohpm`/`hvigorw` 的可信 self-hosted
runner。仓库默认不调度该 job，避免未分配 runner 时 required check 永久排队。
管理员完成 runner 分配后，在 repository 或 organization Actions variables 中设置
`HARMONY_HAR_CI_ENABLED=true` 即可启用。启用后该 job 仍属于 `CI Success` 的依赖，
HAR 构建失败或取消都会阻止合并；来自 fork 的 pull request 始终不会执行
self-hosted job。

The executors are `workflow_dispatch`-only because tags pushed with
`GITHUB_TOKEN` do not trigger downstream workflows. Run an executor by hand
only to debug with `dry_run=true`.
