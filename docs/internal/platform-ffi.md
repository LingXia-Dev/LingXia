# Platform Abstraction and Cross-Platform FFI

> **Audience**: framework developers and maintainers working on `lingxia-platform`,
> `lingxia-messaging`, platform FFI layers, `lingxia-windows-sdk`, `lingxia-device-io`, or the
> native SDKs (`android`, `apple`, `harmony`). Crate layering rules live in
> [`crate-layout.md`](crate-layout.md).

## 1. Mental Model

LingXia keeps its Rust runtime platform-agnostic by concentrating OS capabilities behind one
compile-time `Platform` implementation in `lingxia-platform`, while each host OS bridges native UI
and system callbacks into Rust using the mechanism native to that platform.

```mermaid
flowchart TB
  Runtime["Runtime Crates\n(lingxia-lxapp / lingxia-logic / lingxia-browser)"] --> Platform["lingxia-platform\n(compile-time platform traits)"]
  Runtime --> Messaging["lingxia-messaging\n(Layer 1 async callbacks & events)"]
  Platform --> Android["Android\n(JNI)"]
  Platform --> Apple["Apple\n(swift-bridge + objc2)"]
  Platform --> Harmony["HarmonyOS\n(OHOS N-API)"]
  Platform --> Windows["Windows\n(in-process Rust SDK + contract hooks)"]
```

---

## 2. `lingxia-platform` Trait Conventions

Each build compiles one concrete platform (`android`, `apple`, `harmony`, `windows`, or
`unsupported`). Runtime code sees it through `traits::host::Host`, one bound made of the groups
every platform has:

| Group | What it covers |
| --- | --- |
| `HostEnv` | assets, data and cache dirs, locale, device and hardware facts, store install |
| `Presenter` | show/hide/navigate an lxapp, region moves, main activation, surfaces, launch face |
| `PageChrome` | navigation bar, tab bar, orientation, pull to refresh |
| `Notifications` | local notifications and the app-icon badge |
| `Automation` | windows, screenshots, gestures |
| `AudioBackend`, `Links`, `Connectivity`, media, files, stream decoders, … | as named |

`HostEnv::asset_file` is the path of a packaged asset where the package is a directory, and `None`
where it is an archive (Android, HarmonyOS): then read it as a stream.

What only some hosts have hangs off `Host` as an associated group: `desktop()` gives
`DesktopChrome` (tray, banner, sidebar, Pins, control indicator, autostart) and
`DesktopAutomation` (synthetic mouse and keyboard, window raise); `handheld()` gives
`HandheldDevice` (vibration, phone calls); `installer()` gives `SelfInstall`, and is `None` too
when this install cannot replace itself. A platform without a group names `Absent`, an
uninhabited type, so code for that group cannot run there; `require_desktop(what)` and its
siblings turn the absence into `NOT_SUPPORTED`.

- **Two layers**: the groups every platform has are assembled by blanket impls from hidden
  `Native*` traits (`NativeHost`, `NativeChrome`, `NativeSurfaces`, …) each platform implements;
  the optional groups are implemented directly, and only where they exist. Callers import
  `traits::prelude::*` and never name a `Native*` trait.
- **Chrome answers**: `PageChrome` returns `ChromeApplied::Deferred` (or `ChromeReading::Deferred`)
  when no presenter is mounted yet; that is success, since Rust keeps the state and the first
  presenter reads it.
- **No default bodies**: the traits a platform implements declare methods only. Every platform, `unsupported.rs`
  included, writes each method; absence is `Err(Error::not_supported(..))` in that platform's file,
  never `Ok` with nothing done. A `()`-returning method with nothing to do says why in a comment.
  The only defaults left are `VideoStreamDecoderHandle`'s per-decoder tuning hooks and
  `Host::require_*`.
- **Callers own what absence means**: a caller for which a missing piece of chrome is harmless
  (shell sidebar and Pins, native video player events) skips it on `None` or matches
  `NOT_SUPPORTED` itself; JS-facing chrome is gated by `lx.supports` first.
- **The fake platform**: `fake::FakePlatform` is a sixth implementation that records every call
  (`calls()`, `take_calls()`) and can be scripted to fail (`fail(method, err)`). The `fake` feature
  makes `lingxia_platform::Platform` the fake; it is enabled only from `[dev-dependencies]` or by
  `lingxia/testing`, the facade's test feature that `lingxia build` refuses (`check-crate-layers`
  enforces both), and a release build refuses it. Under the fake a native extension call reaches
  no platform module. Host entry points construct `lingxia_platform::os::Platform` and convert
  with `Platform::from`, so they also compile when feature unification turns the fake on.
- **`Capabilities`**: each platform answers `HostCapabilities::capabilities()` next to its
  implementation (desktop and handheld groups, badge, permissions, pickers); probed facts such as
  macOS autostart or the Windows host tray are read there. `lx.supports`, `lx.control.badge`,
  window placement and the immersive tab-bar inset read this value, never the build target, so
  the fake can answer as any host. A "no" there matches a not-supported call.
- **Notification activation envelope**: Android, HarmonyOS, and Windows share the `lxnotify:v1:`
  URI/launch prefix for notification tap routing; Apple carries the payload in `userInfo`.
- **Free functions for stateless OS facts**: what needs no `Platform` instance and must work
  before init (`disk_space`, `same_volume`) is a free function defined on every target,
  returning `None` where the OS cannot say, not a trait method.
- **Windows layer decoupling**: because `lingxia-platform` (Layer 2) cannot depend on
  `lingxia-windows-sdk` (Layer 6), the SDK installs one `WindowsShell` object
  (`install_windows_shell`, once, before the first lxapp shows) and the facade installs one
  `WindowsRuntimeEvents` sink in `lingxia::windows::init`. The shell's parts (`tray`,
  `switcher`, `managed_surfaces`, `native_components`, `automation`) are `Option`s that turn
  on as each SDK tier installs. With no shell, shell-only methods return
  `not_supported("no Windows shell is installed")` and capabilities report false; surface
  close, dispose, visibility, URL surfaces and toast activation still work through the sink.
  The WebView-window contract stays separate in `lingxia-windows-contract`.

---

## 3. `lingxia-messaging` (Layer 1 Contract)

`lingxia-messaging` lives in Layer 1 so platform adapters, runtime crates, and FFI bridges can
exchange async platform results and pub-sub events without circular crate dependencies.

- **Callbacks**: one-shot callbacks auto-remove on first invocation; stream callbacks are bounded
  and auto-clean when closed; synchronous handlers run inside `catch_unwind`. Error results carry
  shared business codes (such as `2000` for user dismissal).
- **Events**: publishing uses non-blocking `try_send` so platform UI threads never stall on slow
  Rust subscribers.

---

## 4. Per-Platform FFI Architectures

| Platform | Bridge Mechanism | Key Bootstrap & Threading Invariants |
| --- | --- | --- |
| **Android** | JNI | `JNI_OnLoad` stores the `JavaVM` across runtime, platform, and (with `webview`) WebView layers. Caching Java class global refs **must** run inside the Java → native init call (on the app classloader), never in `JNI_OnLoad` where `FindClass` can fail; failed lookups must clear pending JNI exceptions. Non-JNI Rust threads attach per call. |
| **Apple** | Bidirectional `swift-bridge` + `objc2`/`dispatch2` | Generates two Swift packages: Rust → Swift exports (owning the single shared swift-bridge core runtime) and Swift → Rust callbacks (which strips its duplicate core). |
| **HarmonyOS** | OHOS N-API (`napi-ohos`) | Strict init order: initialize the Rust → ArkTS `ThreadSafeFunction` callback channel (`lingxia-messaging`) and GPU page bridge, require a non-null resource manager, wire surface frame capture, and only then boot the runtime. |
| **Windows** | Pure in-process Rust | Host binaries link `lingxia-windows-sdk` (Layer 6) alongside `lingxia` (Layer 5). `lingxia-windows-contract` (Layer 2) holds the shared host backend trait, chrome renderer, aside-panel state, and DirectComposition surface capture hook (for surfaces invisible to GDI). |

Native extensions add one more crossing per platform (a JNI class, a swift-bridge pair, a TSFN
and two N-API exports, a Win32 message-only window); see `native-extensions.md`, section 6.

---

## 5. Threading, Feature Tiers, and Boundary Invariants

- **Windows same-thread requirement**: runtime initialization and the Win32 message loop **must**
  run on the **same OS thread**. Taskbar `AppUserModelID` must be stamped *before* any window
  exists so multiple dev-runner instances stay distinct on the taskbar; entering the message loop
  forces Win32 queue creation and records the thread id so exit requests from WebView2 UI threads
  can post `WM_QUIT` cleanly.
- **`lingxia-windows-sdk` feature tiers**:
  - `host-api`: contract-only bring-your-own-host.
  - `components`: embeddable native view components only; deliberately omits the `lingxia` facade,
    default shell, and message loop.
  - `runtime` / `standard`: full host runtime + message loop.
  - `device-frame` is dev-runner only and is never implied by product features like `browser-shell`.
- **Pending WebView surface waits**: repeated layout commits for the same surface overwrite the
  pending placement target so the latest layout wins when the WebView arrives; a wait timeout
  closes any still-live surface record so zombie records cannot stall later plans.
- **`capture-contract` vs `device-io` boundary**:
  - `capture-contract` is traits and value types only (never part of the app-runtime supertrait, no global
    registry, no dummy unsupported provider). Capture authorization (such as Android
    `MediaProjection`) is acquired fresh per session and never cached.
  - `lingxia-device-io` is sessionless desktop OS I/O. Its one-shot `snapshot` feature stays
    visual-only and **never** enables `capture-contract`; realtime capture and persistent
    remote-control supervision are strictly separate opt-in features.
  - The host's own windows (operations, AX tree, input) never need the Accessibility grant;
    it is checked only when computer-use reaches another process, `doctor` reports it as it
    is, and tests assert the capabilities they use, never the grant.
  - macOS: WebKit serves web content from its own process. Without the grant, recognize such
    an element by its pid and never read it on the main thread: AX stalls there for seconds.

## 6. Page sensors

`lingxia-platform::sensors` owns one worker, `lx-sensors`, that holds every registration of the process. Pages hold leases on it: one set for Logic (`page.sensors`), one for the GPU View's isolate. The runtime starts hardware discovery at bootstrap, and the first Logic context waits up to five seconds for it, so `lx.supports` is frozen with the right answer.

**Who may read.** Any visible lxapp page, never a plugin's. `lingxia::restrict_sensors` narrows that: every restriction must allow, asked before each open and poll on the Logic or View worker, so it must not prompt, wait or do I/O. A caller without an identity is refused. A lease also ends when the system takes its permission away.

**Axes.** `turns` counts the clockwise quarter turns of the device that the display makes up for; a swapped width and height cannot tell the two landscapes apart. While it is unknown a screen lease waits to open and a running one keeps its axes. It is the display of the current activity on Android, of the scene last laid out on iOS, the default display on HarmonyOS and the primary one on Windows. Tilt is positive the way the gyroscope turns: the top edge raised about +x, the right edge lowered about +y.

**Lifetime.** The hiding thread releases Logic's leases itself, so a hung Logic worker keeps no hardware on, and a new page service ends its predecessor's. The View's port belongs to one isolate and checks the shell token and the connection at each call, generation zero of a page without Logic included.

**Rates.**

- Each input runs at its fastest lease's rate. A rate change keeps accepted samples, shake history, filters and the attitude's origin; on HarmonyOS a new rotation rate resubscribes, so filters and origin start anew.
- Motion samples its inputs at 50 ms or faster, since force and attitude pair only within 150 ms. Shake samples at 20 ms, and Android, HarmonyOS and Windows need a driver that can.
- A poll gets the newest reading; a buffered lease keeps 256 and drops the oldest. A source silent for a second or three intervals, whichever is longer, makes its leases pending.
- A failed registration ends its leases, except for two optional inputs: without the attitude the tilt stays, without the system's north the magnetic field does.

**Shake.** One swing of at least 12 m/s² without gravity and one of at least 6 the other way, in either order, 40–300 ms apart: a hand stops about half as hard as it swings. The next shake needs the cooldown to end and 100 ms of calm, so shaking on counts once.

**Time.** Readings carry the sensor's own stamp, turned into monotonic time by the nearest plausible clock, and go out as epoch ms. The offset is read when the first source starts, since monotonic time stands still while a phone sleeps, and kept while any runs, so distances are exact. Hiding a page ends its leases before a phone can sleep; where a source does run across one, as on a desktop, or somebody sets the time, the two clocks part by a second or more and the offset is read again.

| Host | Inputs and limits |
| --- | --- |
| Android | NDK event queue, at most 100 Hz. North comes from `ROTATION_VECTOR`; the magnetic field tells interference and stands in without one. Stamps are boot or monotonic time, by device. |
| iOS | Core Motion, no usage description needed. Activation is asynchronous and may take 100 ms. The compass prefers the magnetic-north frame with the calibrated field of the same sample; starting or ending it resets the attitude. The turning rate comes from device motion, which removes the bias, and the force from the attitude's update unless the accelerometer must run faster. A flip between landscapes lays nothing out, so the orientation is read while sampling. |
| HarmonyOS | OH Sensor. The SDK's module declares the accelerometer and gyroscope permissions. The compass prefers the magnetic rotation vector (259), motion the game rotation vector (262, from API 13). |
| Windows | WinRT in one MTA. It reports changes only, so the worker repeats the reading at hand each interval. Stamps use `PerformanceCount`, else the wall clock. Signs follow the W3C, all three axes of the force negated. The compass gives the heading itself. There is no attitude: it is always `null`. |
| macOS | No sensors. All five keys are false. |

A field outside 15–100 µT, or with less than 2 µT along the ground, makes a heading unreliable whatever the driver says. So does a top edge within 10° of vertical; within 20° it is at most low, because the heading flips there. Without an attitude, gravity is an estimate that discounts acceleration far from 1 g; lasting acceleration still biases it. Windows is exempt from the heading rules: its accuracy is the driver's.

**Simulated pose.** `sensors/simulate.rs`, is behind the `dev` feature, like the system dialog answers. It makes the inputs of a phone held in a pose: the worker drops the hardware's readings and feeds these through the same fusion and leases. `stand_for_phone` gives the Runner every kind before the probe. The pose is given in the axes of the screen as shown and turned back into the device's.

The math is unit-tested. Signs, axes and clocks of a driver are not: check them on a phone.
