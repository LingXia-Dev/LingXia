# Apple SDK

Public Swift entry points for iOS and macOS host apps. A symbol not listed here
is not part of the host-app contract.

## Paths

| If you are... | Use |
|---|---|
| Building a LingXia host app | `Lingxia.quickStart()` + `lingxia.yaml` |
| Embedding LingXia into an existing native app UI | `Lingxia.initializeRuntime()` + `LxAppController` + `LxAppHostView` |

Host UI (windows, asides, tray) is declared in `lingxia.yaml` →
[Surfaces](./project.md#surfaces), never in Swift.

## Quick start

`lingxia new` writes the macOS entry (`macos/Sources/main.swift`); edit it, do not
rewrite it. Keep:

- `Lingxia.runProductCommandIfInvoked()` at top level, before AppKit starts.
- `try Lingxia.quickStart()` in `applicationDidFinishLaunching`.
- `Lingxia.handleAppLink(url:)` in both `application(_:continue:restorationHandler:)`
  (Universal Links) and `application(_:open:)`; without them inbound links never arrive.
- `!Lingxia.handleAppActivation()` from `applicationShouldHandleReopen`, and
  `false` from `applicationShouldTerminateAfterLastWindowClosed`.
- `Lingxia.handleAppTermination()` from `applicationShouldTerminate`; without it quitting
  ends programs still running in the terminal without asking.

`quickStart()` loads the bundled `app.json` and `ui.json`, starts the runtime,
creates the shell, and opens the launch `main` surface.

## Advanced embedding

Only when an existing native app owns its windows and layout, and LingXia is
mounted into one region:

```swift
import AppKit
import lingxia

@MainActor
func mountLingXia(in containerView: NSView) async throws {
    try Lingxia.initializeRuntime()

    let controller = LxAppController()
    Lingxia.activate(controller: controller)

    let hostView = LxAppHostView(controller: controller)
    hostView.translatesAutoresizingMaskIntoConstraints = false
    containerView.addSubview(hostView)

    NSLayoutConstraint.activate([
        hostView.topAnchor.constraint(equalTo: containerView.topAnchor),
        hostView.leadingAnchor.constraint(equalTo: containerView.leadingAnchor),
        hostView.trailingAnchor.constraint(equalTo: containerView.trailingAnchor),
        hostView.bottomAnchor.constraint(equalTo: containerView.bottomAnchor),
    ])

    let session = try await controller.openHomeApp()
    try await hostView.mount(session)
}
```

- One `LxAppController` per native integration flow; one `LxAppHostView` per
  embedded region.
- The host owns window and layout; LingXia owns lxapp sessions and WebView
  attachment.
- `open(path:)` and `openHomeApp(path:)` ask the lxapp's `onOpen` for that page; its start page
  stays below it. A path without params asks nothing when that page is already on the stack.

## Symbols

Signatures live in the `lingxia` SwiftPM package (use Xcode jump-to-definition).
The contract is these symbols plus their request/event/id types:

| Symbol | Role |
|---|---|
| `Lingxia` | `runProductCommandIfInvoked()`, `quickStart()`, `handleAppActivation()`, `handleAppTermination()`, `initializeRuntime()`, `activate(controller:)`, `enableWebViewDebugging()`, `handleAppLink(url:)`, `installNotificationDelegate()`, `displayLanguage`; `LingxiaAppDelegate` (iOS) |
| `LxAppController` | Sessions for advanced embedding: `open` / `openHomeApp` / `navigate` / `close`, `events` stream, interceptors |
| `LxAppHostView` | Embeddable view: `mount` / `unmount` / `dispatch`, `events` stream (`LxAppHostViewRepresentable` for SwiftUI) |
| `L10n` | SDK strings for host-owned native chrome: `L10n.AppMenu.*`, `L10n.Browser.*` |
| `PermissionGate` | iOS: `Lingxia.setPermissionGate(_:)`; `beforePrompt` calls `prompt.proceed()` / `prompt.deny()` before each system permission prompt, `afterPrompt` gets the outcome |

Do not touch `LxAppRuntime.shared`; both entry points wrap it.

## Semantics

- `runProductCommandIfInvoked()` must be the first call in a macOS product
  entrypoint: it runs the commands from `HostAddon::install_product_cli`
  before CLI parsing and returns without starting the runtime on a GUI launch.
- Controller events `didOpen` / `didClose` carry the `LxAppSession`; an
  interceptor returning `.mountInHost(id:)` mounts it into that `LxAppHostView`.
- Host-view events (`didChangeTitle`, `didUpdateCanGoBack`, `didStartLoading`,
  `didFinishLoading`, `didFail`) come from the mounted WebView;
  `dispatch(.triggerCapsuleAction(...))` forwards a capsule action to the
  mounted session.
- `installNotificationDelegate()` belongs in the iOS `App.init()` (before any view appears):
  later, a notification tap that cold-launched the app is lost and the app opens on home.
- `Lingxia.displayLanguage` is the effective display language (saved setting,
  else the system locale). `L10n` strings follow it.
- `PermissionGate` (iOS): App Review rejects an explanation screen with a way
  out before the system prompt, so explain with a single "Continue" that calls
  `proceed()`. `prompt.blocked` means the user denied it before and only
  Settings can grant it. Always call one of the two: an undecided prompt holds
  its caller and every later prompt.

## iOS Packet Tunnel extension

`ios/PacketTunnel/Info.plist` opts in. Provide a SwiftPM executable
product/target named `PacketTunnel`; the build embeds it as
`PlugIns/PacketTunnel.appex` with bundle id `<app bundle id>.PacketTunnel`.
Its entitlements go in `ios/PacketTunnel/PacketTunnel.entitlements`. Device
builds need the Network Extension capability and provisioning for app and
extension.
