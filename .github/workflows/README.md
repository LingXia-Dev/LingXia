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
others (`Build CLI` on macOS and Windows, `Test` for all macOS jobs, once it has built
everything). The others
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

### Lost jobs

GitHub finds no Mac for about one request in three and gives up after 15 minutes. `CI goes on`
(`ci-continue.yml`) repeats such jobs, and those our own Mac left or refused, once the run is over, at most twice (eight times on `main` and `release/*`), and keeps what is green. It
does nothing when a job is really red or ran out of time, when somebody cancelled the run, or when a newer commit or run is
there. Its log says which.

## Our own Mac

GitHub's Macs are few and busy. This lends one of ours to CI. Type it in an up-to-date checkout of
`main`, where `gh` is signed in as an administrator of the repository:

```sh
# once; asks for ADMIN's password there
scripts/ci/mac-runner.sh setup ADMIN@HOST --lock builds/build.lock --harmony tools/command-line-tools
scripts/ci/mac-runner.sh up HOST     # CI may use it
scripts/ci/mac-runner.sh down HOST   # CI may not
```

`HOST` is a name your ssh knows, `ADMIN` your account there. `builds/build.lock` stands for the file
in ADMIN's home that your own builds on that Mac hold with `lockf -k`, so that CI and they take turns
(leave `--lock` out if there is none), and `tools/command-line-tools` for Huawei's command line tools for
HarmonyOS there; both without `~`, for which your shell would put this machine's home.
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

Ordinary pull requests run the Linux checks and use only our own Mac for the checks below.
`ci-tier.sh` selects them by path. The estimates include one shared 11-minute CLI build.

| Change | Checks on our Mac | Minutes |
| --- | --- | ---: |
| Rust, CLI or embedded web runtime | View unit tests, Clippy, View corpus | 31 |
| Apple SDK | example-macos, Apple SDK Source Package, example-ios | 39 |
| macOS or iOS showcase example | Matching example and View corpus | 26 or 27 |
| SDK tooling | Apple SDK Source Package | 18 |
| npm only | View corpus | 16 |
| Docs or CI scripts only | None | 0 |

Overlapping changes share checks. Clippy can run alone in seven minutes. The CLI only builds
when a consumer fits. Windows, Harmony SDK HAR and checks that need GitHub's Macs wait for full CI.
A new push cancels the previous run. A failed check blocks the merge. A skipped one passes.

With `full-ci` or a dispatch on a trusted branch, our Mac can take all eight jobs in
`mac-runner/rules.sh`. GitHub's Macs take the rest, including `automation-macos-showcase`,
`runner-macos-arm64` and `macOS windows and pictures`. CI on `main`, merge groups and release
branches always uses GitHub's machines. The HarmonyOS SDK release has its own rule below.

- **Who chooses.** `Our Mac or GitHub's` plans once after Workflow lint and any Format check.
  It assigns jobs in priority order up to 65 minutes including work other runs have planned.
  Other runs read the plan in the job name `Our Mac: …`. A fork, bot, new package, offline Mac
  or failed plan gets no local jobs. Ordinary pull requests list omissions in the summary.
  Full runs send overflow and unassigned jobs to GitHub where possible.
- **`Harmony SDK HAR`** has no other machine: where the plan does not give it to our Mac, it is skipped
  and `CI Success` accepts that. One that failed or lost the Mac stays red after "Re-run failed jobs"
  too; "Re-run all jobs" builds it again.
- **When the Mac goes away.** `Our Mac: …` watches until each planned job has started. If the Mac does
  nothing for four minutes while a job waits, it cancels the run. `CI goes on` retries unfinished
  checks on the newest run. An ordinary pull request drops the waiting Mac jobs on that retry.
  CI knows the Mac by the repository variable `MAC_RUNNER`, which `up` sets
  and `down` deletes; it cannot see whether the Mac is awake.
- **Your own builds** and CI take turns by the lock, but between two jobs CI keeps it for a minute. A
  build that gets it while a run still has jobs waiting costs that run the Mac. For a day of builds: `down`.
- **Second attempts.** "Re-run failed jobs" reuses the plan without a watch. Only full runs
  can retry Mac jobs on GitHub. A local-only job that started and failed stays red.
  "Re-run all jobs" plans anew.
- **`main` never.** Every job of its runs can write the caches the signed Runner is built with.
- `runner-macos-arm64` builds without the cloud provider in a run our Mac has a part in: what it made may
  have been changed by code of another pull request.
- It builds with its own Xcode, GitHub with the pinned 26.0. What passes here and fails there shows
  on the push to `main`, before any release.
- It takes no job under 12 GB free (`--floor`), and keeps up to 20 GB of build output (`--limit`) beside
  about 6 GB of toolchain and downloads. With 40 GB to share, a job then has at least 8 GB to grow.
- `machine.sh` pins the runner's version. GitHub refuses it 63 days after a newer one.

### HarmonyOS in a release

`SDK / HarmonyOS` (`sdk-release.yml`) needs Huawei's tools and runs on our Mac. While it is off, has no
tools (`setup --harmony`) or does not take the job within four minutes in which it does nothing, the
release goes on without the HarmonyOS SDK and says so in a warning.

- The hook takes this job from the workflow of `main` or a `release/*` branch, for a tag whose commit
  is on one of them. GitHub's machine publishes.
- It meets nothing a pull request left: the hook deletes the checkout, Node.js and temporary files, and
  the job has a home and a target of its own, deleted afterwards. The tools belong to root.
- It gets no secret, and a token that only reads.
- `down` and `up` before a release: that gives the runner a new key, in case a job copied the old one.

### Another job

Add the job to `rules.sh` and `JOBS` in `Our Mac or GitHub's`. Follow the other jobs for `needs`,
`if`, `runs-on` and the first steps. Include it in `ci-tier.sh` if ordinary pull requests need it.
Run `test-mac-runner.sh`, then `down` and `up` to install the new rules.

### What protects the Mac

- Whoever has write access to the repository can run code on it.
- The hook on the Mac refuses forks, bots, `main`, other workflows and other jobs, but for the
  release job above, and ends the runner's worker, because GitHub's runner goes on with some steps
  after a hook that fails.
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
   `all` runs crates → npm packages → SDKs with `@lingxia/view` → CLI/Runner. On a new minor it
   stops before the CLI until Liuli is published; then run `component=cli`. GitHub Releases use the notes committed by the
   version PR; the publish step never regenerates prose after review.

Apart from the CLI patch line, component selection controls what is published,
never its version: everything else moves together at the workspace version, and
any component can be published on its own at that version. If a publish is interrupted, rerun its original
bot-dispatched executor; humans cannot start a new real internal publish directly.

## Everything else is plumbing

| Workflow | Role |
| --- | --- |
| `CI` | Push/PR checks on `main` |
| `CI goes on` | Repeats CI jobs that got no machine |
| `Release Executor / Crates (internal)` | crates.io publish dispatched by Release / 2 |
| `Release Executor / SDK (internal)` | SDK artifact upload, then `@lingxia/view` on npm, dispatched by Release / 2 |
| `Release Executor / CLI (internal)` | CLI binaries and GitHub Release dispatched by Release / 2 |
| `Release Executor / NPM (internal)` | npm publish dispatched by Release / 2 |

The executors are `workflow_dispatch`-only because tags pushed with
`GITHUB_TOKEN` do not trigger downstream workflows. Run an executor by hand
only to debug with `dry_run=true`.
