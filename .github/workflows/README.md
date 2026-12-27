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

GitHub keeps 10 GB of caches and drops the one unused for longest, so what one
run on `main` saves must stay near that, or it drops its own. Only these jobs
save a Rust cache: those every pull request runs (`Build CLI (linux)`, `Check`,
`Control security`, `View fuzz smoke`), and those that hold up or serve many
others (`Build CLI` on macOS and Windows, `Test` for all macOS jobs). The others
build without one, `Android Target` too: it takes four minutes. Gradle's files and the prebuilt WebKit are saved on `main`
too, by `Android SDK Build` and `Windows Target / lint`: GitHub shows a pull
request's own cache to nobody else. Pull requests restore from `main`. A manual
`automation-windows` run also saves the Windows CLI binaries and the host's Rust
dependency cache on its branch. The test shards share the current run's host artifact and never save
Rust caches. Dev-profile builds carry `line-tables-only` debuginfo workflow-wide
to keep those archives and link times small. CLI binary caches remain
fingerprinted by source inputs, runner OS/architecture and toolchain. Resolve
the CLI before SDK resource generation, and pass its path to the bootstrap
action. A cache miss builds from the checkout. Apple bootstrap generates
bindings with `cargo check`; the consuming host build still compiles and links
its actual target/profile.

Web actions install once with the workspace lockfile and use the caller's Node
version (22 by default). When comparing CI performance, separate queue time,
build/test time and cache upload time; the first run of a new Windows suite has
a cold cache. Keep every suite in `CI Success` when changing the matrix.

JavaScript actions use the Node 24 Actions runtime. Self-hosted runners must be
version 2.327.1 or newer; the `setup-node` input still selects the Node version
used by project build and test commands.

## Our own Mac

GitHub's Macs are few and busy. This lends one of ours to CI. Type it in an up-to-date checkout of
`main`, where `gh` is signed in as an administrator of the repository:

```sh
scripts/ci/mac-runner.sh setup ADMIN@HOST --lock builds/build.lock   # once; asks for ADMIN's password there
scripts/ci/mac-runner.sh up HOST     # CI may use it
scripts/ci/mac-runner.sh down HOST   # CI may not
```

`HOST` is a name your ssh knows, `ADMIN` your account there. `builds/build.lock` stands for the file
in ADMIN's home that your own builds on that Mac hold with `lockf -k`, so that CI and they take turns
(leave `--lock` out if there is none); without `~`, for which your shell would put this machine's home.
`HOST` is public in the log of every job: a plain name from `~/.ssh/config`, not an address.

- The first `up`, and the first with a new runner or new rules, takes a few minutes: it pushes a
  branch with a job the Mac must refuse, looks whether it did, and deletes the branch. Only then does
  CI hear of the Mac.
- If strangers' pull requests could run without approval, `up` asks to change that and does it.
- After a restart of the Mac, or when you want it for yourself: `down`, and `up` when CI may have it
  again. `down` waits for the job in hand; `--now` cancels it.
- `status HOST` says what it does. `setup --print` shows every command it would give as
  administrator (all in `mac-runner/admin.sh`). `unsetup ADMIN@HOST` takes it all back.
- While it is up, approve no stranger's run without reading its changes under `.github/`.
- **After any doubt** (a bad package, a run you should not have approved): `down HOST --now --purge`,
  then restart the Mac. If doubt remains, `unsetup` and `setup` again.

### What it does

A full run of a pull request (`full-ci`) or a dispatch on a branch gives it one job at a time, once
Format and Workflow lint are green: `Build CLI (macos)`, then `Apple SDK Source Package` and
`example-ios` as it is idle. A run that starts without it stays without it. Everything else, `main`,
releases, forks, bots, second attempts and pull requests that change a lockfile stay on GitHub's
machines. Nothing built on our Mac is released.

- CI knows the Mac by the repository variable `MAC_RUNNER`, which `up` sets and `down` deletes. There
  is no secret. CI cannot see whether the Mac is awake: a run that chose it and gets no answer for
  three minutes is cancelled, and says with which command it goes on, on GitHub's machines.
- That also happens while another build holds the lock, or under 12 GB free (`--floor`). `up` refuses
  then; if it is up already and you have a day of builds of your own, `down`.
- `runner-macos-arm64` and `example-macos` build without the cloud provider in a run our Mac has a
  part in: what it made may have been changed by code of another pull request.
- It builds with its own Xcode, GitHub with the pinned 26.0. What passes here and fails there shows
  on the push to `main`, before any release.
- It keeps up to 20 GB of build output (`--limit`) beside about 6 GB of toolchain and downloads.
- `machine.sh` pins the runner's version. GitHub refuses it 63 days after a newer one.

### What protects the Mac

- Whoever has write access to the repository can run code on it.
- The hook on the Mac refuses forks, bots, `main`, other workflows and other jobs, and ends the
  runner's worker, because GitHub's runner goes on with some steps after a hook that fails.
- Jobs run as `ci`, a user for them alone, in a sandbox (`sandbox.sb`): no other home, no keychain,
  no window, outward only port 443, and nothing served. A firewall rule keeps `ci` from the Mac's own
  services and the home network; without it no job is taken. The processes a job leaves are ended.
- Kept build output and the home of `ci` are shared by all pull requests. That is why no job there
  is given a secret.
- A job can read the runner's own key. With it somebody can pose as our runner from elsewhere,
  without the hook, and take its jobs until `down`; those jobs carry no secret.

### Worth doing

None of it is needed for the Mac; all of it is good for the repository.

- Organization > People: only those you trust. A member's run needs no approval, even without write
  access.
- Organization > Settings > Authentication security: require two-factor authentication. People shows
  who has none; outside collaborators without it are removed at once.
- Organization > Settings > Actions > General: self-hosted runners for this repository only.
- Repository > Settings > Actions > General: Workflow permissions = Read repository contents (leave
  "create and approve pull requests", Prepare Version PR needs it); and, once every workflow pins its
  actions, "Require actions to be pinned to a full-length commit SHA".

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
