# Runtime compatibility

> 宿主可以大胆升级，小程序可以持续迭代，用户无须为了使用普通小程序而频繁升级宿主 App。

A host should be able to upgrade its SDK independently. An lxapp should
keep shipping fixes to users on older hosts. An ordinary lxapp update
should rarely require users to update the host app.

## Principles

1. **Preserve published behavior.** A major SDK release may change how a
   native host integrates the SDK. Keep the promised lxapp artifacts working
   across that upgrade, including first install, offline reopen and reinstall.
   Test the original signed bytes. Rebuilding from source tests a different claim.
2. **Separate building from running.** The CLI owns a finite build window.
   Raising its floor must never implicitly retire a Runtime reader. Keep a
   reproducible toolchain for each branch that still receives fixes.
3. **Make new requirements explicit.** A dependency, generated wrapper or
   compiler change must not silently raise the minimum SDK. Optional features
   need a capability check and a working fallback. If an essential feature
   requires a newer line, raise the target and retain a compatible release.
4. **Deliver the newest compatible release.** Filter eligible releases before
   ordering them. Keep old branches and exact plugin bytes available. Never
   substitute a different version for a missing pin.
5. **Activate a coherent set.** A published lxapp and its pinned plugins move
   together. A running session keeps its code. Recovery must work without
   executing the failing app and must preserve user data and host authority.
   A transient failure must never permanently disqualify a working release.
6. **Prove support before promising it.** Gate new builds and historical
   execution separately. Verify signatures, extensions, permissions and
   platform capabilities on each supported combination. A version match
   cannot grant access or make a revoked package trustworthy.

## Which version answers which question?

| Question | Source | Rule |
| --- | --- | --- |
| What SDK runs here? | Linked SDK, exposed as `SDK_RUNTIME_VERSION` | Use this value for `runtimeVersion` on latest and plugin range requests. The host product has its own release number. |
| What SDK does the package need? | Built `lxapp.json` or `lxplugin.json` field `minRuntime` | Compare numeric major and minor. A host on 0.40.0 meets 0.40.9. Required features must exist from the first patch of the line. |
| Can this CLI emit the package? | [Build window](../../crates/lingxia-control-protocol/src/dev_session/compat.rs) | The target must lie between `BUILD_TARGET_FLOOR` and the CLI base line, inclusive. |
| Can the host read these bytes? | [Archive reader](../../crates/lingxia-update/src/lib.rs), manifest and actual modules | Check format, engine availability, extension requirements and exact View reader. A sufficiently high SDK version alone gives no guarantee. |
| Is the update newer? | Lxapp or plugin `version` | Compare all three unsigned components numerically. Release versions are immutable. Draft may replace the same version with changed bytes. |
| Does a plugin satisfy the declaration? | Exact version or caret range | `^1.2.0` stays below 2.0.0, `^0.2.1` below 0.3.0, `^0.0.3` admits only 0.0.3. Release publication records the exact result and digest. |
| Which libraries can build it? | Project dependencies and peer ranges | Follow [npm compatibility](release-versioning.md#npm-compatibility). Liuli has its own version. |

Use `version` and `minRuntime` in the public package manifest. No additional
API level, target Runtime or individual engine version fields are required.
The [View module header](view-authoring.md#module-compatibility) identifies
its wire layout. Bridge and Logic compatibility remain SDK obligations.

## Build and launch decisions

- Require an explicit lxapp target. An omitted plugin target takes the CLI
  base line at patch zero. Check the host's SDK pins, package targets and
  resolved dependencies with `lingxia doctor --project --json`.
- A service may raise the advertised minimum. Use that value for early
  refusal. Determine the package's readable line from its own manifest.
  Older packages without a declared floor still undergo manifest and
  execution checks.
- A host below the required line or missing a required engine or linked
  extension can report `hostUpgradeRequired`. An unsupported package format
  reports `appIncompatible`. Preserve separate trust, permission and network
  errors. Follow [activation and recovery](update-pipeline.md#release-activation-and-recovery).
- Keep the released compiler and dependencies for an older target. A newer
  decoder accepting old pages only establishes compatibility in that direction.

## Two host generations

Suppose shop 2.0.0 requires Runtime 2.0 and a later shop 1.9.1 hotfix
requires Runtime 1.0. With both packages eligible in the same channel and
their plugins available, a 1.5 host receives 1.9.1 and a 2.0 host receives
2.0.0. Upgrading the SDK alone does not require rebuilding shop 1.9.1.
An existing install never downgrades just because a server stops offering it.

Use `targetVersion` for both exact pins and encoded plugin caret requests.
Clients that omit `runtimeVersion` need a shared compatible release set or
separate distribution. The same applies when hosts with identical SDK
versions ship different capabilities. Verify this routing before branching.

## Evidence and limits

- The CLI floor and lxapp archive floor are independently set to 0.40.
  An lxapp declaring 0.30.1 fails the current archive floor even on a
  hypothetical 0.41 host. Supporting it needs a reader and historical fixtures.
- The [reader list](../../crates/lingxia-view/src/engine/readers.txt) pairs
  a native decoder with a published contract. The 0.40.0 SDK expects
  `7/3a5ef554981e0803`. The [release gate](../../scripts/release/verify-view-contract.mjs)
  checks declarations. The [CI rendering test](../../.github/workflows/ci.yml)
  loads the tagged View runtime. Neither covers a complete signed lxapp.
- Before claiming support for another line, replay original packages with
  pinned plugins on each supported platform. Cover cold install, offline
  reopen, SDK upgrade, interrupted activation, missing dependencies and
  key rotation. Rehearse an old-branch fix with the pinned CLI.
- Page readiness confirms the current trial. After execution may have
  changed user data, use a higher-version repair. Process death alone is
  insufficient evidence for safe rollback. Server withdrawal stops new
  distribution. Enforcing revocation on an offline device requires a
  separately trusted policy already present on that device.
