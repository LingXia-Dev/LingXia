# Showcase quality checks

## What each layer proves

| Layer | Checks | Evidence |
| --- | --- | --- |
| Logic | Store, draft, watcher, channel and page lifecycle. Native decoding, storage and host services have their own Rust tests. | Package tests and portable Rust gates |
| View | Authoring and wire fixtures for every element in `contracts/view/schema.json`. Focus, layout, rendering and input have native tests. | View package and native jobs |
| Liuli | Component state, Charts, Jinshu, Gallery types and two Gallery flows | Separate results even when jobs share installation |
| Showcase | Mounted page state and bindings, real host Logic and GPU interactions, standalone WebView bridge and separate routed OpenAPI checks | Page tests and desktop reports |
| Device lab | Real hardware, system input, Android receiver and renderer probes, performance | Per-attempt directory and cleanup receipt |
| Release | Exact source commit, npm tarball consumer, native CLI startup, managed SDK host acceptance | Separate source and artifact checks |

A package failure belongs to the owning package. Keep a Showcase regression when the
fault crosses a boundary, for example a successful store write that never updates
the page, or a popover that steals the active editor's focus. Keep the same ID
across platforms when the required behavior is identical.

## Read the member matrix

The public inventory answers which specs exist. The matrix answers which
checks ran at one revision. A dash means the inputs supplied no outcome.
The JSON preserves the case ID, layer, status and available driver evidence.
A named case can assert only part of an API. Keep open checks even for
members with successful cases.

| Column | What a pass establishes |
| --- | --- |
| `unitMock` | A named Logic package test exercised a mock or a page lifecycle contract |
| `wire` | A View element was authored and decoded |
| `pageMock` | A Showcase page action or state change was checked against simulated services |
| `mountedMock` | A rendered Showcase control and page Logic were checked together with simulated services |
| `runner` | A named Gallery control was exercised in the Runner. The machine is recorded separately |
| `macos`, `windows` | A desktop host reported the case with its app and isolation profile |
| `android`, `ios`, `harmony` | A mobile target reported the case. Inspect readiness and the retained lab report for hardware verification |

An argument table checks call contracts, including unsupported and refused
calls. A fixture or denial proves only that path. A member read without a
reviewed assertion mapping is marked observed at most. Designated interactions
require an assertion, the expected action and target, GPU renderer and zero
dropped acts. Input may have been dispatched directly. Use the pressed and
dispatched counters to distinguish driver paths.

Run just the Node evidence and build both matrix formats from the workspace root.

```sh
out=examples/lingxia-showcase/conformance/test-results/matrix
node scripts/automation/node-evidence.mjs "$out/node-evidence.json"
node scripts/automation/showcase-matrix.mjs "$out/matrix" "$out/node-evidence.json"
```

Append collected host JSON, Gallery evidence, local Android summaries or
validated device records to the last command. Use the same HEAD for every
input. For a completed readiness directory, export a fresh device record with
`node scripts/automation/device-evidence.mjs "$(git rev-parse HEAD)" android "$attempt" "$out/lab.json"`.
The Android check rejects common emulator indicators. It cannot authenticate a
device. Local runs retain the installed APK digest separately from the checkout.

CI publishes `showcase-matrix-<attempt>` in Markdown and JSON. The Node
and Gallery observations are separate artifacts. The WebView bridge and
OpenAPI checks remain project outcomes. Package suite totals never fill
individual cells. Add reviewed Node mappings by file and title in
`node-evidence.mjs`. Missing, renamed, duplicate or skipped owners fail the
planned Node check. Keep the original test in its owning package.

## Add a regression

1. Reproduce the bug at the lowest layer that can observe it. Check that
   the assertion fails against the original fault. Separate fixture setup
   from the expected failure. A rejected upload proves nothing if preparing
   its local file already failed.
2. For a binding, use `renderPage` in the Showcase tests. Drive the rendered
   control, call `sync()`, then check the visible result and the arguments
   sent to the service. Exercise cancellation or retry for stale state.
3. Give a host spec a stable ID, app and exact behavior tags. Check a
   second observable effect such as file bytes, a visible change or a
   callback count. Restore state in cleanup.
4. Add portable desktop IDs to `regressions` in `showcase-plan.mjs`,
   register source triggers in `showcase-ci.mjs` and test their route.
   Add mobile cases to the relevant device selection. Keep a gap for
   untested platforms or success paths. A booked picker checks how Logic
   handles the result. Its system UI needs a separate test.
5. Check the focused case's own report entry. Use `requiredReads` where
   the recorder observes an eval call. For interactive View features
   record the expected control and driver action in `interactions`.
   Confirm the gate fails without that evidence.

## Run locally

Use a clean checkout. The plan and collection commands use committed HEAD.
Prepare the npm workspace, build its packages, install example dependencies
and run `lingxia check` in the Showcase lxapp and conformance project.
Use matching CLIs. From the repository root run the following commands.

```sh
quality=scripts/automation/showcase-quality.mjs
node "$quality" plan --base origin/main > /tmp/showcase-plan.json
node -p 'require("/tmp/showcase-plan.json").local.join("\n")'
```

The local change plan shows core groups. Use `plan --full` for full desktop
regression plus the package, page and secondary host suites. Use `--windows 3`
for three Windows jobs. For each shard use an independent output directory or
machine and collect its result with `--shard 1/3`, etc., before running another.
For an exact CI replay use the `plan` object in the CI summary artifact.

Run the printed commands individually from the root on their respective hosts.
For desktop conformance, start the Showcase dev session on that platform.
Start `node examples/lingxia-showcase/conformance/tests/harness/http-fixture.mjs --port 0`
and set `HTTP_BASE` to the printed URL for the duration of the run.
Use a fresh directory per revision and attempt. Collect on each host and bring
the JSON files together before summarizing.

```sh
node scripts/automation/node-evidence.mjs /tmp/showcase-results/node-evidence.json
# After a planned Gallery run, copy its receipt from conformance/test-results.
cp examples/lingxia-showcase/conformance/test-results/gallery/macos/gallery-evidence.json /tmp/showcase-results/
node "$quality" collect --platform macos --dir /tmp/showcase-results
node "$quality" collect --platform windows --dir /tmp/showcase-results
node "$quality" summary --plan /tmp/showcase-plan.json --dir /tmp/showcase-results \
  --json /tmp/showcase-summary.json --matrix /tmp/showcase-matrix
```

Add one `--suite logic=success` style flag per completed suite using the keys
in the plan. Omitted results remain missing. Use `--gate` for a failing exit
code on unmet requirements. Local outcomes are self-reported. CI supplies
step outcomes and downloads previous Actions summaries for the same revision.

## What CI counts

Ordinary PRs keep the existing Linux and internal Mac checks. Use the
`full-ci` label to request hosted desktop runs. Main pushes, the merge
queue and scheduled runs can also run both desktops. Nightly CI has its
own concurrency group. Measure timing separately in the device lab.

The Showcase quality summary is advisory. CI Success still checks the
underlying jobs, including any scheduled desktop tests. The plan lists
required IDs independently of discovery. A skipped or absent owner fails
its requirement. Desktop hosts check scroll edges with a delivered swipe.
Phones also check whether the final row clears the bottom tab bar.

Each Windows shard owes its own IDs. Keep the first report. A desktop
retry can recover a failed selection only when the retry verifies every
failed case. The report keeps the original failure and the retry. On
a partial CI rerun, an unchanged job can supply its most recent successful
evidence from the same run, revision and plan. Earlier failures on the
revision remain visible.

The `showcase-quality-<attempt>` artifact includes the plan, suite outcomes,
per-target cases, reach and gaps. Keep these measurements separate.

- `check-logic-api-coverage.mjs` maps APIs the demo uses to eligible owners.
- `check-public-surface.mjs` checks the public non-namespace `lx.*` catalogue
  for named specs with checks. Platform-specific owners count as authored.
  Review `public-gaps.json` when changing the catalogue. Shape probes,
  argument rows and pending stubs do not count as behavior specs.
- `check-argument-coverage.mjs` compares callable signatures and table keys.
  Review the diff after `--write` updates `argument-members.json`.
- Logic reach intersects declared tags with actual member reads by the
  case's evals. These include property reads. Page-internal calls may be
  invisible. The test assertions establish the outcome. The full Logic gate
  checks the owning case, app, assertions and observed `lx.*` member together.
  Handle methods lack member traces. Inspect their outcome assertions separately.
  On desktops only the current login-item state is written. The gate names
  the unexercised setter. A booked picker proves handling of the returned
  file, cancellation or refusal. It cannot verify the native chooser UI.
- View reach uses designated successful driver actions and targets. All
  public elements have independent wire fixtures. Layout and paint can have
  wire coverage without a designated interaction. A filtered run only reports
  what it saw. Complete device checks require an unfiltered report.

## Device lab

Use dedicated test equipment. The readiness script builds an optimized dev
host in a clean export. Android requires a clean device without the Showcase
dev app, a local test receiver, test photo and the renderer smoke app built
with the renderer fixture. Use the SDK GPU probe setup. The script runs the
share receiver before the slider probe and retains their logs.

```sh
bash scripts/automation/device-readiness.sh --platform android --device SERIAL
node scripts/automation/device-evidence.mjs "$(git rev-parse HEAD)" android ATTEMPT_DIRECTORY
```

For iOS and HarmonyOS provide `LX_DEVICE_HTTP_BASE` and a lab-managed
`LX_ORIENTATION_DEVICE` endpoint. It accepts POST to `/rotate` with JSON
`{"orientation":"portrait"}`, `landscape` or `restore` and returns success
when the device has been turned or restored. For iOS use the [XCUITest fixture](../../examples/lingxia-showcase/conformance/tests/harness/README.md#iphone-input)
for both orientation and touch. Set `LX_IOS_DEVICE` if touch uses a separate URL.
HarmonyOS additionally needs
`LX_HARMONY_DEVICE`. The mobile readiness check requires both refresh-strip captures from the
same passing GPU case. Harmony also checks the native tab states and both video rotation sequences.
The back gesture must release the landscape lock. A separate test must turn the phone
in both directions through the orientation fixture. Keep device control URLs private. Missing equipment or
receipts leave a lab run unverified. The dev build does not prove production startup.

## Release acceptance

Enable `require_source_checks` on a tag or Liuli release to verify the
most recently updated non-cancelled push or scheduled CI for that revision.
For a patch branch, a manual CI run on the same branch can supply the
evidence. Use the full suite. A newer failure or pending rerun supersedes older passes.
The npm release installs the packed files in a separate consumer, imports
Node entries or bundles browser and Liuli sources, and publishes the checked
archives. The CLI smoke runs on matching hosts only.

Run SDK acceptance separately against the downloaded SDK files. Generate
a receipt skeleton from the merged artifact directory and tag commit.
A skeleton leaves the SDK unverified.

```sh
node scripts/automation/sdk-acceptance.mjs dist/sdk-release "$(git rev-parse HEAD)" > receipt.json
node scripts/automation/sdk-acceptance.mjs dist/sdk-release "$(git rev-parse HEAD)" receipt.json
```

Before the second command fill each target with `hostSha256`, `reportSha256`,
`signer`, `device`, `previousVersion`, `reviewer` and an HTTPS `evidence`
link to the retained raw report. Record `physical`, `cleanInstall`, `coldStart`,
`view`, `logic`, `upgradeReadback` and `noDevService` as true only after
verification. Apple requires both iOS and macOS. Keep the reviewed receipt with the lab reports.
The local command recomputes the SDK digests and checks target membership.
SDK publication runs independently. Reviewers verify the linked reports, host signatures
and results. The script does not authenticate external lab claims.

## Local Android regression

Use an installed development host with the matching View contract.
If you built the checkout CLI on another machine, first run
`export LINGXIA_DIALOG_OPERATOR_SDK="$PWD/lingxia-sdk/android"` at the root of
the matching local checkout. The dev session builds the dialog operator there.
From
`examples/lingxia-showcase` run
`lingxia dev --no-build -p android --device SERIAL --name local-phone --background`.
Then from the repository root run one or more of these selections.

```sh
bash scripts/automation/android-local.sh local-phone SERIAL smoke
bash scripts/automation/android-local.sh local-phone SERIAL logic
bash scripts/automation/android-local.sh local-phone SERIAL view
bash scripts/automation/android-local.sh local-phone SERIAL arguments
bash scripts/automation/android-local.sh local-phone SERIAL native
bash scripts/automation/android-local.sh local-phone SERIAL compat
bash scripts/automation/android-local.sh local-phone SERIAL perf
```

The script checks the session, checkout and USB forwarding before driving the
phone. Keep the app foreground and the screen unlocked. The native, compat and full
selections enable the Android UI fixture. Use `compat` on older phones for all
non-timing cases. Layout, input, frame gaps and functional failures still block.
Use `perf` separately to measure timing against the original budgets. For
regression analysis compare the same device, refresh rate, build profile and
workload with matching warm-up. Keep the raw verdicts and report the median
of multiple samples. A single budget miss cannot establish a regression. Use `full` on a dedicated phone to
run without ID or tag filters, including performance and device cases.
Before a full or compat run, enable Location and grant the selected app precise location
access for the Wi-Fi scan. The local script checks this without changing the
phone's permissions. Shown system pickers run after native hierarchy checks
because the two drivers cannot share Android UiAutomation.
Full runs also require the feature and Logic coverage reports to pass. Each run has its own empty profile,
plan, report and summary under `conformance/test-results/local.*`. It leaves
the dev session open. Stop it with `lingxia dev stop local-phone`.

These are local diagnostics. The plan identifies the checkout and records the installed APK digest separately. Filtered runs cannot satisfy clean-export device readiness.
The guest tests assert denied control operations. Successful host exit and
process-lifetime update claims still require a disposable host.

### Run Harmony checks on a local USB phone

Use Node 22.18+ for the device reports so Node can load the exact TypeScript
budgets used by the Showcase page. On macOS, use a connected USB device,
`hdc`, `sips` and a dedicated, already running release-core Showcase dev
session. The app must be unlocked and in front. From the repository root run

```sh
bash scripts/automation/harmony-local.sh local-phone SERIAL smoke
bash scripts/automation/harmony-local.sh local-phone SERIAL native
bash scripts/automation/harmony-local.sh local-phone SERIAL graphics
bash scripts/automation/harmony-local.sh local-phone SERIAL resume
bash scripts/automation/harmony-local.sh local-phone SERIAL pressure
bash scripts/automation/harmony-local.sh local-phone SERIAL view
bash scripts/automation/harmony-local.sh local-phone SERIAL logic
bash scripts/automation/harmony-local.sh local-phone SERIAL arguments
bash scripts/automation/harmony-local.sh local-phone SERIAL perf
bash scripts/automation/harmony-local.sh local-phone SERIAL full
```

The runner checks the session checkout, USB route and focused host PID.
It starts loopback fixtures and removes its own reverse ports on exit.
For an intentional comparison with an existing host, set
`LX_HARMONY_HOST_ROOT` to that session's Showcase project directory.
The session checkout and the suite revision are recorded separately. Neither
authenticates the installed HAP. Local runs always have `readiness: false`.
Keep the report, attachments, plan, summary and final `exit-code` together.
Each run writes `matrix.md` and `matrix.json`. To join several profiles from
the same checkout, pass their `summary.json` files to `showcase-matrix.mjs`.
Check `sessionCheckout` and `machine` before comparing runs. A later passing
run leaves earlier failures visible.

The resume run needs an idle, prewarmed host. It presses Home, verifies the
feedback window closed, and brings the same process back to the foreground.
It requires a new hidden window and a frame presented before the first toast.
The pressure run also starts with an idle hidden window. It sends a low-memory
event to the foreground Showcase process, checks that the window disappears,
then measures a cold toast. The first present must follow the call. The same
200 ms limit applies. Full runs do not inject either lifecycle change.

The smoke run includes two pulls, a native tab round trip, a system back
gesture and compositor sampling during video rotation. The native run adds
keyboard, selection, focus, accessibility and floating-window checks. It
also replaces the first guest page three times, taps through the OS to prove
the new page receives input, and checks the host regains its original page. The
graphics run starts with the filtered Canvas grid that stressed command
buffers on Nova, then replays the sequence around an observed GPU device
loss, from a task restart through native dialogs and full-screen video to
editor input.
The summary retains unexpected host events even after recovery. Check the
original report for the adapter and stack. A short replay cannot establish
stability over a full session. The Logic run checks the six theme members through behavior and observed API
calls. The argument run checks decoding. Only full runs omit all filters
and check feature and Logic coverage. Supply `LX_ORIENTATION_DEVICE` for a
physical turning fixture. Clean-export readiness still requires actual turns.

To check repeated graphics work on a dedicated Nova, keep the same dev host
and USB session alive. Leave Showcase in front and use a fresh output path.

```sh
node scripts/automation/harmony-soak.mjs local-phone SERIAL /tmp/nova-soak
node scripts/automation/harmony-soak.mjs local-phone SERIAL /tmp/nova-grid canvas
```

The default mode runs the graphics sequence twice, opens a toast and checks
the Home round trip in each of three cycles. Canvas mode instead runs 14
filtered grid interactions per cycle. Both send low-memory events to the
Showcase PID after each cycle. Canvas mode also fails if heap allocation
grows by more than 64 MiB between the first and last pressure samples.
The last graphics run checks that drawing and input still work after reclamation.
A restart, skipped case, host incident or missing Vulkan report fails the run.
Keep `steps.jsonl`, `summary.json` and the child directories together. The GPU
samples are allocator bytes at trim time. Process samples are KiB, taken after
returning to the foreground or four seconds after pressure. GL and Graph are
already included in PSS.

Compare the first and third post-pressure samples. Net increases above 8 MiB
of live Vulkan allocations, 32 MiB of GL or native heap PSS, or 64 MiB of
process PSS fail this diagnostic. Inspect allocator reservations, JSVM, swap
and native heap allocation separately. Repeat in the same process to distinguish
warm-up from continued growth. These Nova limits diagnose retention and do
not establish a leak or qualify a release.

To check WebView retention separately, close any guest and leave just the
Showcase host open. Run from the session checkout with a new output directory.

```sh
node scripts/automation/harmony-renderers.mjs --serial SERIAL --session local-phone --out /tmp/webview-round-1
```

The probe pushes five pages and verifies the exact pages, document epochs
and renderer processes on each back operation. It records process dumps and
`samples.jsonl`, closes the guest and leaves the host running. Compare the
host's private memory and PSS at equal stack depths after a warm-up.
A PSS delta alone cannot identify a leak.

### Diagnose slow frames on Android and Harmony

```sh
node scripts/automation/device-perf.mjs PATH_TO_RUN_DIRECTORY
node scripts/automation/android-cadence.mjs SERIAL com.lingxia.example.lxapp.dev > trace.json
node scripts/automation/android-cadence.mjs --replay trace.json
```

Pass the directory containing `report.json` and `attachments/` to the first
command. It checks all eleven timed cases, including Logic progress and
repeated frame revisions for DATA. A skipped scene, debug-only result or
missing measurement fails the check. Compare the same phone, APK or HAP,
refresh rate, thermal conditions and scene. Stage medians can overlap.
`gpuEncode` includes submission work and cannot establish hardware GPU time.

Capture cadence during steady motion in a separate Android run using the
actual foreground package. The probe reads two overlapping SurfaceFlinger
histories on one BLAST surface and reports fresh presentation intervals.
It leaves the buffers intact. Periodic stalls are a reason to correlate a
trace with engine events before changing collection or layout behavior.
