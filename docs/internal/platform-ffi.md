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
