# Runtime compatibility

Hosts can upgrade the SDK independently. Lxapp authors can keep shipping
fixes to older hosts without forcing users to upgrade for ordinary updates.

## Principles

- Preserve published packages across SDK upgrades, including offline reopen.
  Retire a package line only by explicitly raising the reader floor.
- Keep a working toolchain for each supported release branch. Raise an app's
  target only for a required feature. Optional features need a fallback.
- Select the newest compatible release and activate it with its exact
  plugins. A running session keeps its code and a failed update preserves
  user data.

## Build and launch decisions

A Runtime line is `major.minor`. Write `minRuntime` as `major.minor.patch`.
For example, SDK 0.41.0 satisfies 0.41.9. Every required feature must be
available from the first patch of the line.

| Decision | Rule |
| --- | --- |
| Build | `BUILD_TARGET_FLOOR ≤ minRuntime ≤ CLI base line`. Lxapp source must declare the target. If plugin source omits it, the CLI writes its base line at patch zero. |
| Open | `OLDEST_READABLE_PACKAGE_LINE ≤ minRuntime ≤ linked SDK line`. Check the built manifest of every app and plugin, including bundled and installed copies. |
| Republish | A missing, malformed or retired package target yields `appIncompatible`. Publish a compatible plugin first, then rebuild and publish the app. |
| Upgrade host | A target above the SDK line yields `hostUpgradeRequired`. Required engines and linked extensions must also be present. |

The [CLI floor](../../crates/lingxia-control-protocol/src/dev_session/compat.rs)
and [reader floor](../../crates/lingxia-update/src/lib.rs) are independent.
Raising the first stops new builds for a line. Raising the second blocks
existing packages on that host. Neither follows the SDK version automatically.
[View modules](view-authoring.md#module-compatibility) also need an exact
reader for their ABI and contract. GPU releases require a target of 0.41 or
newer. The host reader supplies the JS runtime for that contract.

A project's `@lingxia/*` packages are on the line of its `minRuntime`, which may be
older than the CLI's. `check`, `build` and `dev` install what `package.json` names, then
refuse another line and print the command that fixes it. `dev` runs the View runtime of the project's own package.

A published page keeps its look on a newer host. A new default therefore
travels on the wire: the new JS runtime writes it on every root, and the host
reads a missing field as the behavior from before the field existed. Test it
with what the older runtime writes for such a page, as
`text-autospace.0.41.json` does for `textAutospace`.

## Serving two host generations

Send the linked SDK as `runtimeVersion`. Filter by channel, target and
Runtime compatibility before ordering package versions by all three numeric
components. A service may advertise a stricter minimum. Its response cannot
supply a missing package target.

Suppose shop 1.9.1 requires Runtime 1.0 and shop 2.0.0 requires 2.0.
With both lines supported, a 1.5 host gets 1.9.1 and a 2.0 host gets 2.0.0.
Keep both releases and their pinned plugins available. See
[selection and recovery](update-pipeline.md#lxapp-and-plugin-selection).
