# HTTP fixture

`http-fixture.mjs` is a dependency-free server for the transfer contracts:
deterministic bytes with a known digest, a trickled stream for progress and
cancel, a truncated response, arbitrary status codes, and a multipart endpoint
that echoes back the field names, filename, MIME type, and byte count it
received. Testing `lx.network.download` / `lx.network.upload` against the public
internet imports its flakiness and cannot produce those failure modes at all.

```bash
node tests/harness/http-fixture.mjs --port 0   # prints the base URL
lxdev test tests/ --arg httpBase=http://127.0.0.1:<port>
```

It also serves `fixtures/browser/*.html` under `/browser/` for the host-browser
page-driver tests (`platform/desktop/browser-page.test.ts`), and `/browser/files`
writes two temp files and returns their absolute paths for `setInputFiles`.

On the same port it answers WebSocket handshakes, for `api/web-socket.test.ts`: `/echo`
(`?headers` first reports what the handshake carried, `?protocol=` picks a subprotocol), `/close?code=`,
`/drop`, `/flood` (then 4001 if a ping was answered, 4002 if not), `/silent`, which neither reads nor
answers, and `/pcm`, paced 20 ms audio frames. Any status as the path (`/401`) refuses with it.

## Reaching it from an lxapp

`is_domain_allowed` and the rebinding guard in
`crates/lingxia-logic/src/fs/network_security.rs` both reject non-public
addresses before the effective policy is consulted. Both relax for one case: a
dev session, on a host the grant allows — Showcase home gets `*` public
network, and a dev session then also allows loopback. A standalone Runner is a
guest: with no provider it is unrestricted (dev session then allows loopback);
an explicit grant still needs `*` or `127.0.0.1`. A
release build has no dev session, so a shipped app still cannot reach the
user's network.

That grants no new authority: a dev session already carries an automation
channel that evaluates arbitrary code in the Logic runtime. What it buys is a
deterministic fixture instead of the public internet.

## Known gaps

- **The response `Content-Type` is ignored.** `download_extension`
  (`crates/lingxia-logic/src/fs/download.rs`) maps `image/png` and friends, but
  `build_user_cache_download_request` (`crates/lingxia-transfer/src/download/
  manager.rs`) hardcodes `mime_type: None` and the manager only ever propagates
  the *caller's* hint, so that branch is dead. A download whose URL has no file
  extension lands as `.bin` with type `application/octet-stream`. Hence
  `/file/<name>` alongside `/bytes`.
- The Android runner starts this fixture and reverses its port through adb;
  transfer, media, and browser cases run without a separately managed server.
  The Windows runner still requires a supplied fixture.

## Android system input

`run-android-showcase.ps1` also starts `android-device-fixture.mjs` for the selected
ADB serial and forwards its ephemeral loopback port. Its random capability URL
is passed as `--secret-arg androidDevice=...`. Specs without it skip physical
gestures and OS dialogs. The fixture only accepts validated taps, swipes (of a finger or a pen),
Back/Enter/Tab/Escape keys, display size, and fresh UIAutomator hierarchies;
it does not accept shell commands. The runner closes its process and reverse
mapping when finished.

## Harmony system input

`harmony-device-fixture.mjs` does the same for one HarmonyOS device through hdc:
validated `uitest` taps, long presses and swipes (an edge swipe is the system back gesture), the
`uitest dumpLayout` view tree, and composited-screen pixels from
`snapshot_display`, which it reads through macOS `sips`. Start it and forward
its port, then pass its URL:

```bash
node tests/harness/harmony-device-fixture.mjs --device <serial> --port 55321
hdc -t <serial> rport tcp:55321 tcp:55321
lxdev test tests/top-layer-device.test.ts --secret-arg harmonyDevice=<printed URL>
```

## iPhone input

On a trusted test LAN, connect an unlocked development iPhone to a Mac with
Xcode signing configured. Run this from the conformance directory in a separate
terminal. Use the Mac and iPhone IPv4 addresses on that LAN.

```bash
node tests/harness/ios-device-fixture.mjs --team "$TEAM" --device "$UDID" --host "$MAC_IP" --phone "$PHONE_IP"
```

Keep the printed URL private. Set it as `LX_ORIENTATION_DEVICE` for device
readiness or pass both arguments to a local run with Showcase in the foreground.

```bash
lxdev test --preset ios --secret-arg "iosDevice=$LX_ORIENTATION_DEVICE" \
  --secret-arg "orientationDevice=$LX_ORIENTATION_DEVICE" --arg "httpBase=$HTTP_BASE"
```

The fixture builds a signed UI test runner and accepts only that phone's
requests for tab taps, pull and rotation. It targets the Showcase dev bundle.
It starts in portrait for the catalogue and restores the original orientation on normal shutdown. Stop it with Ctrl-C after the run. The phone session expires after an hour.
