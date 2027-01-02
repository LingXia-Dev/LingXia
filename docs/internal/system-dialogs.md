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
  frame client (`frame.rs`), the Android and iOS backends, primitives
  and the dismiss loop (`drive.rs`). `operator_relay.rs` answers the wire.
- `tools/lingxia-cli/src/platform/android/dialog_operator.rs`: the artifact.
- `lingxia-sdk/android/dialog-operator`: the device process, an R8-minified
  APK that `app_process` runs from its path. Its own Gradle module at the SDK
  root; no host includes it.

## Artifact

- A checkout CLI builds it with `gradlew -p lingxia-sdk/android
  :lingxia-dialog-operator:assembleRelease -Plingxia.operator.build=<key>`.
  For a checkout CLI copied from another machine, set
  `LINGXIA_DIALOG_OPERATOR_SDK` before starting the dev session to the absolute
  path of the matching local `lingxia-sdk/android` source tree. The CLI runs
  Gradle from that tree. Release CLIs ignore this override.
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
may cover the point. On Android, permission prompts and share sheets are
dismiss-only; an iOS permission prompt is click-only (see "iOS").
`fill` focuses the field, then revalidates the ref whole (record, window,
generation, fingerprint, path, class, id, bounds), refreshes the node, and
sets the text only if it is still editable and it and its window are focused.

Android fixtures are MediaStore Downloads rows the operator process makes as
the shell user (`document.*` ops), through the hidden `IContentProvider` the
`content` tool uses; a ROM whose provider matches none of its calling
conventions answers `unsupported_api`, and fixtures are `unsupported` there.
A create stages a pending row under a random name, requires exactly one shell
row of it, re-checks the name right before publishing and the published name
after; the CLI refuses a reported row of another name or owner.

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
the phone on USB, read from `adb devices -l` (a `usb:` field, or the bare port
of a newer adb); doctor and the backend use the same reading.

## HarmonyOS

`operator/harmony.rs` drives the file pickers over `hdc shell uitest` from the
`lingxia dev` process. The picker (`FilePickerUIExtAbility`) is accepted only
while the screen is unlocked, the app's pid shows the window that holds the
picker's `ModalPage > UIExtensionComponent`, and `aa dump -e` shows exactly one
foreground picker ability whose root host is the app; all of it is re-read
around every tap. A drive keeps to the picker instance it started on. Nothing
is typed: input would overwrite the clipboard.

- Fixtures go into `Download` by `hdc file send`, under a name with an
  operator-made random token; a document id is the file's inode.
- As the shell user nothing in `Download` can be created exclusively,
  renamed, linked or made a directory, so a create is check-absent, send,
  check that a fresh inode holds the sent bytes, and a write or remove re-checks
  the inode right before it. The window left is that of a writer that creates
  the exact random path within the ~0.3 s between check and act; anything else
  that does not match is reported and left in place.
- The app's grant cannot unlink, so a verified shown save is removed by the dev
  session at settle, only when it is the one new file of the confirmed name
  seen right after the picker closed and the app's grant names that inode.

## iOS

`operator/ios.rs` answers the app's permission prompts for `lxdev` on an iPhone
on USB. It takes no test run's hold: `ensure` is `unavailable`.

- The runner (`lingxia-sdk/apple/dialog-operator`, an XCUITest bundle outside
  the Swift package) is embedded in the CLI as source and built on first use
  with the team that signed the app under test, cached per sources, team,
  Xcode and phone, and rebuilt when its profile lapses. It stays installed on
  the phone and does nothing without a dev session.
- `xcodebuild test-without-building` runs it in a process group of its own with
  a 0700 directory; a stop closes the connection, then ends the group and
  removes the directory. The runner ends when its connection closes, or after
  30 s without one.
- The runner listens on the phone's 127.0.0.1 and is reached through `usbmuxd`,
  never over Wi-Fi. Its environment lands in Xcode's result bundle, so it holds
  no secret: each start agrees a key by X25519 + HKDF-SHA256. The CLI's public
  key goes in, the runner prints its own once under the start's nonce, and
  both keys, port, build and protocol are bound into the frames' key. Two
  different ready keys, or a key that gives no secret, fail the start. The
  first authenticated hello closes the listener.
- iOS never says whose prompt is up. It is the app's only when it is the one
  alert, the app is in front, and the title quotes the app's name; it is
  clickable only when its message is also exactly one of the app's own
  `*UsageDescription` texts, for permissions checked on a phone (`VERIFIED` in
  `ios/prompt.rs`). A notification prompt has no text of the app's, so it is
  shown and never clicked.
- Unlike Android, a click may allow: the prompt is proven the app's, and the
  developer names the button by ref. The runner taps once, only while the
  screen still shows exactly the snapshot's prompt. A prompt still up
  afterwards is `ambiguous`; one that follows needs its own snapshot. An
  interruption monitor keeps XCTest from answering alerts by itself.
- `dismiss` and `fill` are `unsupported`. With VoiceOver on, taps are refused.

## Shown answers (runtime)

`t.app.system.answer(kind, answer, { shown: true })` lets the real dialog
appear and has the operator answer it. Behind `lingxia-automation/system-answer`
and `lingxia-platform/dev`; `presented()` is plain `call().await` without them.
Nothing of it reaches a product: `lingxia build --release` refuses `devtools`, the only
capability that turns these features on (`a_product_feature_set_never_reaches_development_code`).

- Every OS-dialog call site in `lingxia-logic` runs inside
  `lingxia_platform::dialog_scope::presented(appid, kind, …)`. The test
  `every_answerable_kind_is_presented_in_a_dialog_scope` fails a new kind or
  call site left outside it.
- One FIFO queue per `(appid, kind)`, booked and shown mixed. A hook reads
  only its own scope's answer: an unscoped call (no app) takes nothing. The
  platform call is made inside the scope (`presented` takes a factory), so a
  platform that reads its answer when called still reads its own app's. A
  booked answer the platform never read is reported to its owner. A booked
  save is created exclusively, as one normal path component on every platform
  (no drive prefix, UNC root, `\`, `:` stream or reserved name) in a private
  directory, and removed only while its file identity (inode, or Windows file
  index) still matches: the file is first renamed into a private directory
  beside it and checked there, so a file swapped in is never unlinked; one
  that is not the save's goes back by a non-replacing link, or is reported
  where it was left. A save that fails midway removes its partial file the
  same way.
- A shown head holds the host-wide presentation gate from arm to completion.
  Arm is bounded at 10 s, completion at 5 s. After arming, the final
  authority check (attempt still open, token current, connection epoch
  unchanged) runs under the registry lock; a failed check cancels the drive
  and the platform never presents. The runtime names each drive (`requestId`)
  before `present`. Every presentation that does not complete (a failed or
  timed-out arm, a revoke, a lost completion, a dropped call even while
  arming) cancels that drive with the gate held and lets the gate go only on
  a terminal reply (`canceled`, `performed`, `failed`); a failed cancel or a
  `canceling` reply releases the attempt's token instead.
- A shown open fails closed (`presented_refusable`): its handle reaches the
  app only when the outcome is verified as the arranged one and the drive did
  not fail (`DriveReport.status == failed`, its `error` quoted). Anything else
  (mismatch, an outcome the dev session never took, a completion timeout, an
  attempt ended mid-completion, a cancel that returned a document) gives the
  app an error and releases the grant, unless a live handle still names it.
- Finalization closes the attempt's admission in the same step as the reclaim:
  a booking that arrives later is refused, and no queue hands out an answer of
  a closed attempt or an ended run.
- The attempt's first operator use claims a token (`claim {runId, attempt,
  runtimeEpoch}`); concurrent first uses share it, a reconnect claims anew,
  and every await is followed by an admission recheck.
- A shown pick takes only a document the same attempt created, and is
  verified on the exact grant (percent-decoded) the dev session minted. A
  shown save is verified on the saved name (the request's `suggestedName`
  when the answer names none); HarmonyOS refuses a name other than the
  suggested one at arm time.
- Only a verified save of this answer's own drive, which created a document
  no handle named before, is deleted, through the app's own grant
  (`delete_file_handle_document`, Rust and dev only; the SDKs carry no delete),
  and only its handle forgotten. Anything less certain is left in place and
  fails cleanup.
