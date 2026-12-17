# System dialogs: the dialog operator

The dev session's hand on a phone's OS dialogs (save and open pickers,
permission prompts, share sheets). It serves `lxdev host system snapshot |
click | fill | dismiss`. It exists only in `lingxia dev`: `session.*` never
reaches a product's local-control socket, and `AppCommand` has no `system`.

## Pieces

- `crates/lingxia-control-protocol`: `methods::session::operator` (names, the
  peer allowlist, error codes and their exit slugs) and `system_dialog`
  (kinds, `OperatorDoctor`, `DialogInfo`, `SnapshotNode`).
- `tools/lingxia-cli/src/commands/dev/operator/`: lifecycle (`mod.rs`), the
  frame client (`frame.rs`), the Android backend (`android.rs`), primitives
  and the dismiss loop (`drive.rs`). `operator_relay.rs` answers the wire.
- `tools/lingxia-cli/src/platform/android/dialog_operator.rs`: the artifact.
- `lingxia-sdk/android/dialog-operator`: the device process, an R8-minified
  APK that `app_process` runs from its path. Its own Gradle module at the SDK
  root; no host includes it.

## Artifact

- A checkout CLI builds it with `gradlew -p lingxia-sdk/android
  :lingxia-dialog-operator:assembleRelease -Plingxia.operator.build=<key>`.
  The key is SHA-256 over the module's files, the version catalogue, wrapper
  and properties, build-tools and `java -version`. A release CLI downloads
  `lingxia-dialog-operator-android-<version>.apk` from its own release and
  checks it against `SHASUMS256-<version>.txt`; its build id is
  `release-<version>`.
- The APK is found through `output-metadata.json`. A built one must keep
  `Main.main` in R8's `seeds.txt`; built or downloaded, it must hold exactly
  one `classes.dex` with a `class_def` for `Lcom/lingxia/dialogoperator/Main;`
  and a method of it named `main`. This is a structural check, not a proof
  that the process starts: the device's `ready` line is that.
- On the phone it lives at `/data/local/tmp/lingxia-dialog-operator-<digest12>.apk`,
  checked by full SHA-256 and replaced by push to a temporary name, check,
  rename. Pruning takes only names of exactly that form (12 lower-case hex),
  rebuilt from the digest, over 7 days old, and only when `ps -A -o args`
  answered: a running operator carries its `<digest12>` in argv, since
  `CLASSPATH` is environment and `ps` does not show it. A file another
  session pushed less than 7 days ago is never touched.

## Start and transport

- `adb shell CLASSPATH=<apk> app_process /system/bin com.lingxia.dialogoperator.Main <digest12>`.
  Stdin line 1 carries `{secret, socket, protocol, build, package, user}`;
  the secret (32 random bytes per start) is never in argv or on disk, and a
  malformed line is reported with a fixed message, never echoed. The process
  binds the abstract socket, then prints one `ready` (protocol, build, API)
  or `error` line of at most 4 KiB (`uiautomation_busy`: another
  UiAutomation client holds the phone). Stdin EOF makes the process drop
  UiAutomation and exit; the CLI closes stdin, waits a second, then kills
  the `adb shell`.
- The CLI forwards `tcp:0` to `localabstract:<socket>`. The device accepts
  only uid 2000 or 0; the secret is the authentication.
- Frames: `u32 len BE | HMAC-SHA256 | body`. The length is checked against the
  cap (64 KiB to the phone, 4 MiB back) before the body is read, the MAC
  before it is parsed. The MAC input is the concatenation of: for the hellos
  `c2s|hello|` + body and `s2c|hello|` + clientNonce + body; afterwards
  `<dir>|<clientNonce>|<serverNonce>|` + seq as 8 bytes big-endian + `|` +
  body, `seq` from 1 per direction. A replayed, reordered or foreign frame
  fails. Any transport or MAC failure kills the connection and fails the
  start; the next use starts a fresh one.
- Each read and write runs against one absolute deadline (hello 2 s on both
  sides, the device closing a socket whose hello is not done by then; an op
  its own bound plus 2 s). At the deadline the CLI sends
  `{"op":"cancel","args":{"id":n}}` best effort and drops the connection.
  The device handles `cancel` on its reader thread; its worker checks before
  every act and answers `{"id":n,"error":{"code":"canceled"}}`. A closed
  connection cancels whatever runs, and the next connection is accepted only
  after the old worker has stopped.
- Both `ready.build` and the hello's build must be the artifact's build.

## Ownership

Before every act the device re-reads `dumpsys activity activities` (a
`dumpsys` that fails, times out or exits non-zero is no verdict). A dialog is
the app's only when its record is resumed, runs for the app's Android user,
was launched from the app's uid, returns its result to an activity of the app
in the same task (a share sheet: sits in the app's task), and is the dialog
component resolved at start for its action. Only a record's direct field
lines are read; a dialog record missing a field, without a state, or giving
two values for one is not owned; any record in a state the operator does not
know, a resumed picker with an unclassified action (alone or beside another
dialog), and two resumed dialogs are not owned, never "no dialog". The
window acted on is the one accessibility window of that package.

Global input (a tap, Back) goes to whatever is on top, so before each the
bound window must be the focused, active one, and for a tap no higher window
may cover the point. Permission prompts and share sheets are dismiss-only.
`fill` focuses the field, then revalidates the ref whole (record, window,
generation, fingerprint, path, class, id, bounds), refreshes the node, and
sets the text only if it is still editable and it and its window are focused.

## Refs

Public refs `eN` come from one counter for the whole session, so no number
is reused: one from an older snapshot, from before a restart or a dismiss is
`stale` and can never name a node of a newer tree. The CLI maps a live ref to
the device's ref of the latest snapshot; the device then accepts it only
while the record, window, window set (generation; the IME excluded) and the
whole tree (fingerprint; a field's own text excluded) are unchanged, and the
node at its path is the class, id and bounds the snapshot saw.

`click` uses `ACTION_CLICK` on a clickable button and falls back to a finger
tap at the node's centre if nothing changed within 300 ms, rebinding right
before the tap. With TalkBack on a tap only moves its focus, so taps are
refused `unavailable`.

`dismiss` presses Back one at a time with a fresh check, bound to the record
the first Back went to, at most four times. No dialog up is "none" (not an
error); a dialog not provably the app's is `permission`; a dump after Back
that shows neither the dialog gone nor still the app's is `ambiguous`.

## Lifetime

See `dev-session.md`, "Dialog operator". A stop during a start wins: what the
start produced is stopped. `doctor` never starts anything. The operator needs
the phone on USB, read from `adb devices -l` (a `usb:` field); doctor and the
backend use the same reading.
