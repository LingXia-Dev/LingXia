import AppKit
import os.log
@_spi(Runner) import lingxia

@_silgen_name("lingxia_runner_request_device")
private func requestDevice(_ id: UnsafePointer<CChar>)

struct RunnerWebTarget {
    let url: URL
    let tabId: String
    let ownerAppId: String
    let ownerSessionId: UInt64
}

/// Simulated system appearance of the device screen. Applied as the
/// application's `NSAppearance`, which is what the SDK reads to resolve an
/// lxapp's scheme — never injected into page DOM, which stays the app's own
/// override channel.
public enum RunnerAppearance: String, CaseIterable, Sendable {
    case auto
    case light
    case dark

    var nsAppearance: NSAppearance? {
        switch self {
        case .auto: return nil
        case .light: return NSAppearance(named: .aqua)
        case .dark: return NSAppearance(named: .darkAqua)
        }
    }

    var displayName: String {
        switch self {
        case .auto: return "Auto"
        case .light: return "Light"
        case .dark: return "Dark"
        }
    }
}

/// LingXia Runner - Development tool with Simulator mode
/// Provides Xcode-like simulator interface for testing LxApps
@MainActor
public class RunnerApp {
    public static let shared = RunnerApp()
    private static let log = OSLog(subsystem: "LingXiaRunner", category: "RunnerApp")
    
    private var windowController: SimulatorWindowController?
    private var webTarget: RunnerWebTarget?
    private var surfaceShellHost: RunnerSurfaceShellHost?
    private var controller: LxAppController?
    private var controllerEventsTask: Task<Void, Never>?
    private let appMenu = RunnerAppMenu()
    private var pendingPhoneLifecycleReopens: [String: (appId: String, path: String, sessionId: UInt64)] = [:]
    /// App ids whose next phone reopen should cold restart the webview,
    /// keeping the device-frame window visible instead of rebuilding it.
    private var phoneRestartReloadPending: Set<String> = []
    /// The lxapp stack behind the current phone window: opening another lxapp
    /// suspends the current window (hidden, session and page stack intact);
    /// closing the one on top reveals it again.
    private var suspendedPhoneControllers: [SimulatorWindowController] = []
    /// The lxapp risen as a bottom sheet over the phone window. It is not on the
    /// lxapp stack: the opener stays current in the runtime and keeps running.
    private var sheetController: SimulatorWindowController?
    private var sheetSessionId: UInt64 = 0
    /// Sheets taken down after the runtime closed them, whose `.didClose` is still to come.
    private var retiredSheetSessions: Set<UInt64> = []
    /// App ids in a surface-shell (pad/desktop) restart — the runner stands down on
    /// `.didClose` and lets the runtime's recreate re-attach the fresh session.
    private var pendingSurfaceLifecycleReopens: Set<String> = []
    private let headlessWebTarget =
        ProcessInfo.processInfo.environment["LINGXIA_RUNNER_HEADLESS"] == "1"
    private(set) var selectedDeviceSize: MobileDeviceSize = .defaultDevice
    private(set) var activePosture: RunnerDevicePosture? = MobileDeviceSize.defaultDevice.defaultPosture
    private(set) var deviceOrientation: RunnerDeviceOrientation = .portrait
    private(set) var deviceSize: MobileDeviceSize = .defaultDevice
    private(set) var simulatedAppearance: RunnerAppearance = .auto
    /// The simulated system text size, a factor of the default.
    private(set) var simulatedTextScale: CGFloat = 1
    /// The simulated increased-contrast setting.
    private(set) var simulatedHighContrast = false
    /// The enclosing host's home lxapp, when that is what `lingxia dev`
    /// launched: like the real host, it gets no capsule.
    private let hostHomeAppId: String? = ProcessInfo.processInfo
        .environment["LINGXIA_RUNNER_HOST_HOME_APP_ID"]
        .flatMap { $0.isEmpty ? nil : $0 }
    
    private init() {
        activePosture = selectedDeviceSize.activePosture ?? selectedDeviceSize.defaultPosture
        let initialDevice = selectedDeviceSize.withPosture(activePosture)
        deviceOrientation = Self.defaultOrientation(for: initialDevice)
        deviceSize = initialDevice.oriented(deviceOrientation)
        RunnerUserAgentPolicy.shared.setProfile(selectedDeviceSize.browserProfile)
        LingxiaRunnerSPI.GpuPage.setPixelRatio(selectedDeviceSize.pixelRatio)
        LingxiaRunnerSPI.GpuPage.setHardware(selectedDeviceSize.hardware?.json)
        LingxiaRunnerSPI.GpuPage.setHinge(Self.encodedHingeJSON(deviceSize.activeHinge))
        RunnerSupport.PageChrome.setCapsuleRectProvider { [weak self] appId in
            self?.sheetController?.capsuleRect(for: appId)
                ?? self?.windowController?.capsuleRect(for: appId)
        }
        LingxiaRunnerSPI.PageChrome.setTabBarInsetProvider { [weak self] appId in
            self?.sheetController?.floatingTabBarInset(for: appId)
                ?? self?.windowController?.floatingTabBarInset(for: appId)
        }
        // A page under the simulated status bar refreshes below it, as on a
        // device; the SDK cannot see runner chrome on its own.
        RunnerSupport.PullToRefresh.setTopInsetProvider { container in
            (container.window?.windowController as? SimulatorWindowController)?
                .statusBarOverlap(of: container) ?? 0
        }
    }

    /// Pads and desktops read most naturally in landscape; phones in portrait;
    /// foldables follow their active posture's natural aspect ratio.
    private static func defaultOrientation(for device: MobileDeviceSize) -> RunnerDeviceOrientation {
        guard device.supportsOrientation else { return .portrait }
        if let posture = device.activePosture {
            return posture.width > posture.height ? .landscape : .portrait
        }
        return (device.shape == .pad || device.shape == .desktop) ? .landscape : .portrait
    }
    
    // MARK: - Configuration
    
    /// Set device size for the Runner window
    /// This can be called to change device while running
    public func setDeviceSize(_ size: MobileDeviceSize) {
        size.id.withCString { requestDevice($0) }
    }

    /// Apply a device, optional posture, and optional explicit orientation as one host update.
    /// A nil orientation preserves the selector's existing family behavior.
    func applyDeviceSize(
        _ size: MobileDeviceSize,
        orientation: RunnerDeviceOrientation?,
        posture: RunnerDevicePosture? = nil
    ) {
        let shapeChanged = size.shape != selectedDeviceSize.shape
        let deviceChanged = size.id != selectedDeviceSize.id
        let resolvedPosture: RunnerDevicePosture?
        if let posture {
            resolvedPosture = size.posture(id: posture.id) ?? posture
        } else if !deviceChanged, let current = activePosture, let kept = size.posture(id: current.id) {
            resolvedPosture = kept
        } else {
            resolvedPosture = size.defaultPosture
        }

        let postureChanged = resolvedPosture?.id != activePosture?.id
        selectedDeviceSize = size
        activePosture = resolvedPosture
        let postured = size.withPosture(resolvedPosture)
        if let orientation, postured.supportsOrientation {
            deviceOrientation = orientation
        } else if shapeChanged || !postured.supportsOrientation || (postured.hasPostures && (deviceChanged || postureChanged)) {
            // Reset to the shape's (or posture's) natural orientation on a
            // device-family or foldable-posture change; keep rotation within a flat family.
            deviceOrientation = Self.defaultOrientation(for: postured)
        }
        LingxiaRunnerSPI.GpuPage.changeDevice {
            LingxiaRunnerSPI.GpuPage.setPixelRatio(size.pixelRatio)
            LingxiaRunnerSPI.GpuPage.setHardware(size.hardware?.json)
            applyDeviceConfiguration()
        }
    }

    /// Switch the active posture of the currently selected foldable device without
    /// restarting the hosted lxapp.
    public func setDevicePosture(_ posture: RunnerDevicePosture) {
        guard let matched = selectedDeviceSize.posture(id: posture.id) else { return }
        guard activePosture?.id != matched.id else { return }
        activePosture = matched
        let postured = selectedDeviceSize.withPosture(matched)
        deviceOrientation = Self.defaultOrientation(for: postured)
        applyDeviceConfiguration()
    }

    @discardableResult
    public func setDevicePosture(id: String) -> Bool {
        guard let matched = selectedDeviceSize.posture(id: id) else { return false }
        setDevicePosture(matched)
        return true
    }

    public func setDeviceOrientation(_ orientation: RunnerDeviceOrientation) {
        guard selectedDeviceSize.supportsOrientation else { return }
        deviceOrientation = orientation
        applyDeviceConfiguration()
    }

    public func toggleDeviceOrientation() {
        setDeviceOrientation(deviceOrientation.toggled)
    }

    /// Posted after the simulated appearance changes, whatever the entry point
    /// (toolbar toggle, selector menu, `lxdev simulate set`).
    public static let appearanceDidChange = Notification.Name("LingXiaRunnerAppearanceDidChange")

    /// Pin or release the simulated appearance of the device screen.
    /// The simulated device's text size and contrast; GPU pages read them as the system's.
    func setAccessibility(textScale: CGFloat?, highContrast: Bool?) {
        if let textScale { simulatedTextScale = textScale }
        if let highContrast { simulatedHighContrast = highContrast }
        LingxiaRunnerSPI.GpuPage.setAccessibility(
            textScale: simulatedTextScale, highContrast: simulatedHighContrast)
    }

    public func setAppearance(_ appearance: RunnerAppearance) {
        simulatedAppearance = appearance
        applyAppearanceToHosts()
        NotificationCenter.default.post(name: Self.appearanceDidChange, object: nil)
    }

    /// Whether `appId`'s window draws the capsule: every lxapp but the host's
    /// home one, as on the real host.
    func capsuleShown(for appId: String) -> Bool {
        appId != hostHomeAppId
    }

    func capsuleDidBecomeReady(_ controller: SimulatorWindowController) {
        guard windowController === controller || sheetController === controller else { return }
        refreshCapsulePageChrome(for: controller)
    }

    private func refreshCapsulePageChrome(for controller: SimulatorWindowController) {
        controller.applyCapsuleVisibility()
        guard controller.webTargetTabId == nil else { return }
        RunnerSupport.PageChrome.republish(appId: controller.appId)
    }

    /// The simulated screen stands in for a device's system appearance, so pin
    /// it where the SDK looks for one.
    ///
    /// Windows alone are not enough. A hosted WebView does not inherit its
    /// scheme from the window: `LxAppAppearanceRegistry` assigns
    /// `webView.appearance` outright, from a scheme the runtime resolves
    /// against `NSApp.effectiveAppearance`, and re-resolves only when the KVO
    /// on `NSApp` fires. Pinning windows left that untouched, so the simulator
    /// chrome flipped while the lxapp kept the Mac's own scheme.
    private func applyAppearanceToHosts() {
        let appearance = simulatedAppearance.nsAppearance
        NSApp.appearance = appearance
        windowController?.window?.appearance = appearance
        for suspended in suspendedPhoneControllers {
            suspended.window?.appearance = appearance
        }
        sheetController?.window?.appearance = appearance
        surfaceShellHost?.shell.window?.appearance = appearance
    }

    private static func encodedHingeJSON(_ hinge: RunnerHingeSpec?) -> String? {
        guard let hinge,
              let data = try? JSONEncoder().encode(hinge),
              let json = String(data: data, encoding: .utf8)
        else {
            return nil
        }
        return json
    }

    private func applyDeviceConfiguration() {
        RunnerUserAgentPolicy.shared.setProfile(
            selectedDeviceSize.browserProfile
        )
        let posturedDevice = selectedDeviceSize.withPosture(activePosture)
        let effectiveDevice = posturedDevice.oriented(deviceOrientation)
        // Sheets are a phone presentation: a pad or desktop shell takes the sheet down.
        if !effectiveDevice.usesPhoneChrome {
            tearDownSheet(animated: false)
        }
        LingxiaRunnerSPI.GpuPage.setHinge(Self.encodedHingeJSON(effectiveDevice.activeHinge))
        // Resolve `showOn` against the simulated machine rather than the Mac the
        // runner happens to be. A tablet or foldable counts as mobile: an iPad
        // build is `target_os = "ios"`, so a real one reports mobile, and the
        // simulator has to agree with the device. Its desktop-like sidebar comes
        // from the short side (`>= 600`), which `usesSurfaceShell` decides separately.
        LingxiaRunnerSPI.Tabs.setSimulatedHostClass(
            mobile: selectedDeviceSize.shape != .desktop,
            pad: selectedDeviceSize.shape == .pad
                || (selectedDeviceSize.shape == .fold && effectiveDevice.hasRegularShortSide)
        )
        deviceSize = effectiveDevice
        SimulatorWindowController.setWindowSize(effectiveDevice)
        configureOpenURLHandlingForCurrentShape()
        os_log(
            "Device size changed to: %@ %@",
            log: Self.log,
            type: .info,
            effectiveDevice.orientedDisplayName,
            effectiveDevice.sizeDescription
        )

        if let webTarget {
            if effectiveDevice.usesSurfaceShell {
                switchWebTargetToSurfaceShell(webTarget, device: effectiveDevice)
            } else {
                switchWebTargetToPhone(webTarget, device: effectiveDevice)
            }
        } else if effectiveDevice.usesSurfaceShell {
            switchToSurfaceShellHost(device: effectiveDevice)
        } else {
            switchToPhoneSimulatorHost(device: effectiveDevice)
        }
        // Freshly created or revealed hosts must inherit the pinned appearance.
        applyAppearanceToHosts()
        // A float stays over its lxapp, which may now be in another window; once more
        // after this turn, when the new host has laid out.
        LingxiaRunnerSPI.SurfaceViewport.relayoutFloats()
        DispatchQueue.main.async { LingxiaRunnerSPI.SurfaceViewport.relayoutFloats() }
    }

    public func bind(controller: LxAppController) {
        self.controller = controller
        appMenu.installIfNeeded()
        configureOpenURLHandlingForCurrentShape()
        controllerEventsTask?.cancel()
        controllerEventsTask = Task { [weak self, controller] in
            for await event in controller.events {
                guard let self else { return }
                switch event {
                case .didNavigate(let sessionId, let path, let pageInstanceId, let animation):
                    guard let session = controller.sessions[sessionId] else { continue }
                    self.handleNavigation(
                        appId: session.appId,
                        path: path,
                        pageInstanceId: pageInstanceId,
                        animationType: animation
                    )
                case .didClose(let session):
                    RunnerSupport.Runtime.removeSessionId(for: session.appId)
                    // Keep the shared shell tab list in sync regardless of the
                    // current device shape — a stale tab would resurface in
                    // the sidebar after a later switch to desktop.
                    let shellActiveAppId = RunnerSupport.Runtime.removeShellTab(for: session.appId)
                    if self.closeSheetFromRuntime(session) {
                        continue
                    }
                    if let phoneHost = self.windowController, phoneHost.appId == session.appId {
                        if let pending = self.pendingPhoneLifecycleReopens.removeValue(forKey: session.appId) {
                            // Cold restart: reload the webview so the device frame
                            // never disappears.
                            self.phoneRestartReloadPending.insert(session.appId)
                            self.reopenCurrentAppAfterLifecycleAction(pending)
                        } else if let previous = self.suspendedPhoneControllers.popLast() {
                            // A closed lxapp reveals the one it covered — same
                            // window object, so its page stack is untouched.
                            phoneHost.closeFromRuntime()
                            self.confirmRuntimeClose(session)
                            self.windowController = previous
                            previous.window?.appearance = self.simulatedAppearance.nsAppearance
                            // closeFromRuntime recorded where the closed window stood.
                            previous.takeLastPlacement()
                            RunnerFront.show(previous.window)
                            self.alignPhoneHostWithRuntime(previous)
                            self.refreshCapsulePageChrome(for: previous)
                        } else {
                            phoneHost.closeFromRuntime()
                            self.confirmRuntimeClose(session)
                            self.revealRuntimeCurrentOrHome(
                                closedAppId: session.appId, controller: controller)
                        }
                    } else if self.surfaceShellHost?.appId == session.appId {
                        if self.pendingSurfaceLifecycleReopens.remove(session.appId) != nil {
                            // Restart: the runtime's recreate re-attaches the fresh
                            // session through the shell; the runner stands down.
                        } else if let next = shellActiveAppId {
                            // The shell already switched to the surviving tab
                            // (its page state intact) — just realign the host
                            // record; reopening home would clobber that page.
                            self.confirmRuntimeClose(session)
                            self.surfaceShellHost?.noteActiveLxApp(appId: next)
                        } else {
                            self.confirmRuntimeClose(session)
                            self.reopenHomeAfterRuntimeClose(appId: session.appId, controller: controller)
                        }
                    }
                default:
                    continue
                }
            }
        }
    }

    /// A runtime-initiated close (e.g. capsule) only hides the lxapp and waits
    /// for the host to confirm the UI is gone. The phone host suppresses the
    /// window-close notification, so without this echo the closed lxapp stays
    /// on the runtime navigation stack with an empty page stack — and every
    /// later reveal or shape switch reads that stale state (home page shown,
    /// tabbar items missing). Synchronous, so runtime queries right after
    /// already see the popped stack.
    private func confirmRuntimeClose(_ session: LxAppSession) {
        _ = onLxappClosed(session.appId, session.id.rawValue)
    }

    /// Show whatever the runtime navigation stack now has on top, at its real
    /// current page; fall back to home only when the stack is empty (this is
    /// how a close after a desktop→phone switch finds the lxapp that was
    /// never suspended into a phone window).
    private func revealRuntimeCurrentOrHome(closedAppId: String, controller: LxAppController) {
        let current = getCurrentLxApp()
        let appId = current.appid.toString()
        if !appId.isEmpty, appId != closedAppId, current.session_id > 0 {
            openInPhoneSimulator(
                appId: appId,
                path: current.path.toString(),
                sessionId: current.session_id
            )
        } else {
            reopenHomeAfterRuntimeClose(appId: closedAppId, controller: controller)
        }
    }

    /// The runtime's page for `appId` when it is the stack-top lxapp; the
    /// host caches miss navigations they didn't host (tab switches, pages
    /// opened while the app lived in the other shape).
    private func runtimePath(for appId: String, fallback: String) -> String {
        let current = getCurrentLxApp()
        let path = current.path.toString()
        return (current.appid.toString() == appId && !path.isEmpty) ? path : fallback
    }

    /// Realign a revealed phone host with the runtime's authoritative page —
    /// the host cache misses navigations that happened while it was covered,
    /// and re-navigating also re-attaches the webview if the closed lxapp
    /// had taken over the attachment.
    private func alignPhoneHostWithRuntime(_ host: SimulatorWindowController) {
        let path = runtimePath(for: host.appId, fallback: host.currentPath)
        host.navigate(to: path)
        RunnerSupport.Runtime.setCurrentApp(appId: host.appId, path: path)
    }

    private func reopenHomeAfterRuntimeClose(appId: String, controller: LxAppController) {
        os_log("Runner reopening home after runtime close appId=%@", log: Self.log, type: .info, appId)
        Task { @MainActor [weak self, controller] in
            guard self != nil else { return }
            _ = try? await controller.openHomeApp()
        }
    }

    private func configureOpenURLHandlingForCurrentShape() {
        installRunnerOpenURLHandler()
    }

    private func installRunnerOpenURLHandler() {
        os_log("Installing Runner openURL self handler", log: Self.log, type: .info)
        RunnerSupport.Runtime.setOpenUrlHandler { [weak self] ownerAppId, ownerSessionId, url, aside in
            self?.handleOpenURL(
                ownerAppId: ownerAppId,
                ownerSessionId: ownerSessionId,
                url: url,
                aside: aside
            ) ?? false
        }
    }
    
    // MARK: - LxApp Management

    /// Open an ordinary web development target without creating an lxapp.
    public func openWeb(url: URL) throws {
        let ownerAppId = RunnerSupport.Browser.builtinAppId
        guard let tabId = RunnerSupport.Browser.openTab(url: url.absoluteString),
              let ownerSessionId = RunnerSupport.Runtime.sessionId(for: ownerAppId),
              ownerSessionId > 0 else {
            throw NSError(
                domain: "LingXiaRunner.WebTarget",
                code: 1,
                userInfo: [NSLocalizedDescriptionKey: "Failed to open managed self browser"]
            )
        }
        if let previous = webTarget {
            _ = RunnerSupport.Browser.closeTab(tabId: previous.tabId)
        }
        let target = RunnerWebTarget(
            url: url,
            tabId: tabId,
            ownerAppId: ownerAppId,
            ownerSessionId: ownerSessionId
        )
        webTarget = target
        surfaceShellHost?.shell.window?.close()
        surfaceShellHost = nil
        windowController?.window?.close()
        windowController = nil
        if deviceSize.usesSurfaceShell {
            openWebInSurfaceShell(target, device: deviceSize)
        } else {
            openWebInPhoneSimulator(target, device: deviceSize)
        }
        applyAppearanceToHosts()
    }
    
    /// Open LxApp in Simulator window. `sheet` carries the options of a bottom-sheet
    /// open; it rises over the phone window, and opens as usual where there is none.
    public func openLxApp(appId: String, path: String = "", sheet: String? = nil) {
        if let sheet, let opener = sheetOpener(for: appId) {
            openSheet(appId: appId, path: path, options: RunnerSheetOptions.parse(sheet), opener: opener)
            return
        }
        webTarget = nil
        os_log("Runner openLxApp: %@ at path: %@", log: Self.log, type: .info, appId, path)

        let sessionId = RunnerSupport.Runtime.sessionId(for: appId) ?? getLxAppSessionId(appId)
        guard sessionId > 0 else {
            os_log("Missing session for %@", log: Self.log, type: .error, appId)
            return
        }

        let resolvedPath = resolveOpenPath(appId: appId, requestedPath: path, sessionId: sessionId)
        guard !resolvedPath.isEmpty else {
            os_log("Runner openLxApp rejected by Rust for %@", log: Self.log, type: .info, appId)
            return
        }

        RunnerSupport.Runtime.setSessionId(sessionId, for: appId)
        RunnerSupport.Runtime.setCurrentApp(appId: appId, path: resolvedPath)
        if pendingPhoneLifecycleReopens[appId]?.sessionId != sessionId {
            pendingPhoneLifecycleReopens.removeValue(forKey: appId)
        }

        if deviceSize.usesSurfaceShell {
            openInSurfaceShell(appId: appId, path: resolvedPath, sessionId: sessionId)
        } else {
            openInPhoneSimulator(appId: appId, path: resolvedPath, sessionId: sessionId)
        }
        applyAppearanceToHosts()
    }

    private func openInPhoneSimulator(appId: String, path: String, sessionId: UInt64) {
        // Every return path below either creates, resumes, or reveals a phone
        // window; all of them must inherit the pinned appearance.
        defer { applyAppearanceToHosts() }
        surfaceShellHost?.hideForHostSwitch()
        if let controller {
            Lingxia.activate(controller: controller)
        }
        installRunnerOpenURLHandler()
        RunnerSupport.Runtime.setSessionId(sessionId, for: appId)
        RunnerSupport.Runtime.setCurrentApp(appId: appId, path: path)

        if let existingController = windowController, existingController.appId == appId {
            existingController.applyDeviceChange(deviceSize)
            RunnerFront.show(existingController.window)
            if phoneRestartReloadPending.remove(appId) != nil {
                // Fresh session after a cold restart: swap the inner webview.
                existingController.reloadContentForRestart(path: path)
            } else {
                existingController.navigate(to: path)
            }
            refreshCapsulePageChrome(for: existingController)
            // A sheet still over this window keeps the SDK's current page.
            if let sheet = sheetController {
                RunnerSupport.Runtime.setCurrentApp(appId: sheet.appId, path: sheet.currentPath)
            }
            return
        }

        // A full-screen lxapp covers the sheet's opener: the sheet goes with it.
        if let sheet = sheetController, sheet.appId == appId {
            // The sheet's own app moved onto the stack; its session carries on there.
            sheetController = nil
            sheetSessionId = 0
            sheet.closeSheet(animated: false)
        } else {
            tearDownSheet(animated: false)
        }

        // Suspend the current phone window instead of discarding it — its
        // session and page stack stay intact for when the new lxapp closes.
        if let current = windowController {
            current.suspend()
            suspendedPhoneControllers.append(current)
        }
        // Reopening an lxapp that is already suspended resumes its window.
        if let index = suspendedPhoneControllers.lastIndex(where: { $0.appId == appId }) {
            let resumed = suspendedPhoneControllers.remove(at: index)
            resumed.applyDeviceChange(deviceSize)
            resumed.takeLastPlacement()
            RunnerFront.show(resumed.window)
            windowController = resumed
            resumed.navigate(to: path)
            refreshCapsulePageChrome(for: resumed)
            return
        }

        let controller = SimulatorWindowController(appId: appId, path: path)
        RunnerFront.show(controller.window)

        windowController = controller
        refreshCapsulePageChrome(for: controller)
    }

    private func openInSurfaceShell(appId: String, path: String, sessionId: UInt64, movesAsides: Bool = false) {
        defer { applyAppearanceToHosts() }
        guard let controller else {
            os_log("Runner controller not configured", log: Self.log, type: .error)
            return
        }

        windowController?.detachForHostSwitch()
        windowController = nil

        if let host = surfaceShellHost {
            host.applyDevice(deviceSize)
            host.open(appId: appId, path: path, sessionId: sessionId, movesAsides: movesAsides)
            return
        }

        let host = RunnerSurfaceShellHost(
            controller: controller,
            appId: appId,
            path: path,
            sessionId: sessionId,
            device: deviceSize,
            movesAsides: movesAsides
        )
        host.onClose = { [weak self] closedHost in
            guard self?.surfaceShellHost === closedHost else { return }
            self?.surfaceShellHost = nil
        }
        surfaceShellHost = host
    }

    private func openWebInPhoneSimulator(_ target: RunnerWebTarget, device: MobileDeviceSize) {
        surfaceShellHost?.hideForHostSwitch()
        if let host = windowController, host.webTargetTabId == target.tabId {
            host.applyDeviceChange(device)
            if !headlessWebTarget {
                RunnerFront.show(host.window)
            }
            return
        }
        let host = SimulatorWindowController(
            webTarget: target,
            headless: headlessWebTarget
        )
        restoreBrowserTabs(in: host, target: target)
        if !headlessWebTarget {
            RunnerFront.show(host.window)
        }
        windowController = host
    }

    private func openWebInSurfaceShell(_ target: RunnerWebTarget, device: MobileDeviceSize) {
        guard let controller else {
            os_log("Runner controller not configured", log: Self.log, type: .error)
            return
        }
        if let host = windowController {
            host.detachForHostSwitch()
            windowController = nil
        }
        if let host = surfaceShellHost {
            host.activate()
            host.applyDevice(device)
            restoreBrowserTabs(in: host, target: target)
            return
        }
        let host = RunnerSurfaceShellHost(
            controller: controller,
            webTarget: target,
            device: device,
            headless: headlessWebTarget
        )
        host.onClose = { [weak self] closedHost in
            guard let self, self.surfaceShellHost === closedHost else { return }
            self.surfaceShellHost = nil
            if self.webTarget?.tabId == target.tabId {
                _ = RunnerSupport.Browser.closeTab(tabId: target.tabId)
                self.webTarget = nil
            }
        }
        surfaceShellHost = host
        restoreBrowserTabs(in: host, target: target)
    }

    private func browserTabIdsForRestore(_ target: RunnerWebTarget) -> [String] {
        var ids = RunnerSupport.Browser.tabIds()
        if !ids.contains(target.tabId) {
            ids.append(target.tabId)
        }
        let active = RunnerSupport.Browser.currentTabId() ?? target.tabId
        ids.removeAll { $0 == active }
        ids.append(active)
        return ids
    }

    private func restoreBrowserTabs(
        in host: SimulatorWindowController,
        target: RunnerWebTarget
    ) {
        for tabId in browserTabIdsForRestore(target) {
            host.presentBrowserTab(
                id: tabId,
                ownerAppId: target.ownerAppId,
                ownerSessionId: target.ownerSessionId
            )
        }
    }

    private func restoreBrowserTabs(
        in host: RunnerSurfaceShellHost,
        target: RunnerWebTarget
    ) {
        for tabId in browserTabIdsForRestore(target) {
            host.presentBrowserTab(id: tabId)
        }
    }

    // MARK: - Bottom sheet

    /// The phone window a sheet of `appId` would rise over; nil where sheets are not shown
    /// (pad/desktop shell, a web target, or the app opening over itself).
    private func sheetOpener(for appId: String) -> SimulatorWindowController? {
        guard webTarget == nil, deviceSize.usesPhoneChrome,
              let opener = windowController, opener.webTargetTabId == nil,
              opener.appId != appId
        else { return nil }
        return opener
    }

    private func openSheet(
        appId: String,
        path: String,
        options: RunnerSheetOptions,
        opener: SimulatorWindowController
    ) {
        os_log("Runner openSheet: %@ at path: %@", log: Self.log, type: .info, appId, path)
        let sessionId = RunnerSupport.Runtime.sessionId(for: appId) ?? getLxAppSessionId(appId)
        guard sessionId > 0 else {
            os_log("Missing session for sheet %@", log: Self.log, type: .error, appId)
            return
        }
        let resolvedPath = resolveOpenPath(appId: appId, requestedPath: path, sessionId: sessionId)
        guard !resolvedPath.isEmpty else {
            os_log("Runner openSheet rejected by Rust for %@", log: Self.log, type: .info, appId)
            // Nothing shows: give back the sheet the runtime claimed.
            _ = onLxappClosed(appId, sessionId)
            return
        }
        RunnerSupport.Runtime.setSessionId(sessionId, for: appId)
        pendingPhoneLifecycleReopens.removeValue(forKey: appId)
        // The runtime moved the app off the stack: a window it left behind is stale.
        if let index = suspendedPhoneControllers.firstIndex(where: { $0.appId == appId }) {
            suspendedPhoneControllers.remove(at: index).detachForHostSwitch()
        }

        if let sheet = sheetController, sheet.appId == appId {
            sheetSessionId = sessionId
            RunnerSupport.Runtime.setCurrentApp(appId: appId, path: resolvedPath)
            sheet.updateSheetOptions(options)
            sheet.navigate(to: resolvedPath)
            refreshCapsulePageChrome(for: sheet)
            return
        }
        tearDownSheet(animated: false)

        // The SDK's single current page follows what has focus, as on iOS; the
        // runtime's current lxapp stays the opener.
        RunnerSupport.Runtime.setCurrentApp(appId: appId, path: resolvedPath)
        let sheet = SimulatorWindowController(
            sheetAppId: appId, path: resolvedPath, options: options, opener: opener)
        sheetController = sheet
        sheetSessionId = sessionId
        sheet.window?.appearance = simulatedAppearance.nsAppearance
        sheet.presentSheet()
    }

    /// The user closed the sheet: grabber drag, backdrop tap, or its capsule.
    func dismissSheetByUser(_ sheet: SimulatorWindowController) {
        guard sheetController === sheet else { return }
        tearDownSheet(animated: true)
    }

    /// The sheet's window closed without the runner closing it (an lxapp close action).
    func sheetWindowClosed(_ sheet: SimulatorWindowController) {
        guard sheetController === sheet else { return }
        sheetController = nil
        let sessionId = sheetSessionId
        sheetSessionId = 0
        releaseSheet(sheet, sessionId: sessionId)
    }

    /// A phone window going away takes the sheet over it along.
    func phoneWindowWillClose(_ controller: SimulatorWindowController) {
        guard let sheet = sheetController, sheet.sheetOpener === controller else { return }
        tearDownSheet(animated: false)
    }

    func sheetCapsuleAction(_ action: String, from sheet: SimulatorWindowController) {
        guard sheetController === sheet else { return }
        let handled = onLxappEvent(sheet.appId, LxAppUiEventType.CapsuleClick, action)
        os_log(
            "Runner sheet action=%@ appId=%@ handled=%{public}@",
            log: Self.log, type: .info, action, sheet.appId, handled ? "true" : "false")
    }

    /// Take the sheet down from the runner's side. One the runtime still has open closes
    /// as the user's; one it already closed waits for its `.didClose`.
    private func tearDownSheet(animated: Bool) {
        guard let sheet = sheetController else { return }
        sheetController = nil
        let sessionId = sheetSessionId
        sheetSessionId = 0
        sheet.closeSheet(animated: animated)
        releaseSheet(sheet, sessionId: sessionId)
    }

    private func releaseSheet(_ sheet: SimulatorWindowController, sessionId: UInt64) {
        let stillOpen = controller?.sessions[LxAppSessionID(rawValue: sessionId)] != nil
        if stillOpen {
            _ = onLxappClosed(sheet.appId, sessionId)
            discardSession(appId: sheet.appId, sessionId: sessionId)
            if RunnerSupport.Runtime.sessionId(for: sheet.appId) == sessionId {
                RunnerSupport.Runtime.removeSessionId(for: sheet.appId)
            }
        } else if sessionId > 0 {
            retiredSheetSessions.insert(sessionId)
        }
        restoreCurrentAfterSheet(sheet)
    }

    /// The runtime closed an lxapp: when it is the sheet, it slides away and the
    /// opener under it carries on. True when the close was a sheet's.
    private func closeSheetFromRuntime(_ session: LxAppSession) -> Bool {
        let sessionId = session.id.rawValue
        if let sheet = sheetController, sheet.appId == session.appId, sheetSessionId == sessionId {
            sheetController = nil
            sheetSessionId = 0
            sheet.closeSheet(animated: true)
            confirmRuntimeClose(session)
            restoreCurrentAfterSheet(sheet)
            return true
        }
        if retiredSheetSessions.remove(sessionId) != nil {
            confirmRuntimeClose(session)
            return true
        }
        return false
    }

    /// Hand the SDK's current page back to the opener, unless something else took it.
    private func restoreCurrentAfterSheet(_ sheet: SimulatorWindowController) {
        guard RunnerSupport.Runtime.currentAppId() == sheet.appId,
              let opener = windowController, opener.webTargetTabId == nil else { return }
        RunnerSupport.Runtime.setCurrentApp(
            appId: opener.appId,
            path: runtimePath(for: opener.appId, fallback: opener.currentPath))
        refreshCapsulePageChrome(for: opener)
    }

    private func resolveOpenPath(appId: String, requestedPath: String, sessionId: UInt64) -> String {
        let created = createPageInstance(appId, requestedPath, sessionId, 0, "", false, true)
        guard created.ok else {
            os_log(
                "Runner createPageInstance rejected appId=%@ session=%{public}llu error=%@",
                log: Self.log,
                type: .info,
                appId,
                sessionId,
                created.error.toString()
            )
            return ""
        }
        return created.resolved_path.toString()
    }
    
    /// Open home LxApp
    public func openHomeLxApp() async {
        guard let controller else {
            os_log("Runner controller not configured", log: Self.log, type: .error)
            return
        }
        _ = try? await controller.openHomeApp()
    }
    
    /// Navigate to path in current LxApp
    public func navigate(to path: String) {
        handleNavigation(
            appId: windowController?.appId ?? surfaceShellHost?.appId ?? "",
            path: path,
            pageInstanceId: nil,
            animationType: .none
        )
    }

    private func handleOpenURL(
        ownerAppId: String,
        ownerSessionId: UInt64,
        url rawURL: String,
        aside: Bool
    ) -> Bool {
        var phoneHost = windowController?.appId == ownerAppId ? windowController : nil
        var surfaceHost = surfaceShellHost?.appId == ownerAppId ? surfaceShellHost : nil
        // In-page new-tab requests (`target="_blank"` / `window.open`) are owned
        // by the builtin browser app, not the lxapp, so they don't match either
        // host's appId. Route them to whichever host is presenting the browser.
        let isBuiltinBrowserTab = ownerAppId == RunnerSupport.Browser.builtinAppId
        if phoneHost == nil, surfaceHost == nil, isBuiltinBrowserTab {
            if windowController?.isPresentingBrowser == true {
                phoneHost = windowController
            } else if let host = surfaceShellHost {
                surfaceHost = host
            }
        }
        guard phoneHost != nil || surfaceHost != nil else {
            os_log("Runner rejected self openURL for non-active appId=%@", log: Self.log, type: .info, ownerAppId)
            return false
        }
        // The builtin browser's session isn't tracked in the lxapp session map,
        // and a new-tab request from a live browser tab is inherently current —
        // so only staleness-check lxapp-owned (`target="self"`) opens.
        if !isBuiltinBrowserTab {
            guard RunnerSupport.Runtime.sessionId(for: ownerAppId) == ownerSessionId else {
                os_log("Runner rejected self openURL for stale session appId=%@ session=%{public}llu", log: Self.log, type: .info, ownerAppId, ownerSessionId)
                return false
            }
        }
        guard let tabId = RunnerSupport.Browser.openTab(
            ownerAppId: ownerAppId,
            ownerSessionId: ownerSessionId,
            url: rawURL,
            aside: aside
        ) else {
            os_log("Runner failed to open browser tab for appId=%@ url=%@", log: Self.log, type: .error, ownerAppId, rawURL)
            return false
        }

        os_log("Runner presenting browser tab appId=%@ tab=%@ url=%@", log: Self.log, type: .info, ownerAppId, tabId, rawURL)
        if let phoneHost {
            phoneHost.presentBrowserTab(id: tabId, ownerAppId: ownerAppId, ownerSessionId: ownerSessionId)
        } else {
            surfaceHost?.presentBrowserTab(id: tabId)
        }
        return true
    }
    
    /// Handle navigation with animation type (called from SDK handler)
    /// `pageInstanceId` names the page to present; nil presents the app's
    /// current page.
    public func handleNavigation(
        appId: String,
        path: String,
        pageInstanceId: String?,
        animationType: LxAppAnimation
    ) {
        if let sheet = sheetController, sheet.appId == appId {
            sheet.navigate(to: path, pageInstanceId: pageInstanceId, animationType: animationType)
            return
        }
        if let sheet = sheetController, let opener = windowController, opener.appId == appId {
            // The SDK tracks one current page: lend it to the opener while it navigates
            // under the sheet, then give it back.
            RunnerSupport.Runtime.setCurrentApp(appId: appId, path: opener.currentPath)
            opener.navigate(to: path, pageInstanceId: pageInstanceId, animationType: animationType)
            RunnerSupport.Runtime.setCurrentApp(appId: sheet.appId, path: sheet.currentPath)
            return
        }
        if windowController?.appId == appId {
            windowController?.navigate(
                to: path, pageInstanceId: pageInstanceId, animationType: animationType)
        } else if let host = surfaceShellHost, host.appId == appId {
            host.navigate(to: path, pageInstanceId: pageInstanceId, animationType: animationType)
        }
    }
    
    /// Close current LxApp
    public func closeLxApp() {
        windowController?.window?.close()
        windowController = nil
        surfaceShellHost?.shell.window?.close()
        surfaceShellHost = nil
    }

    public func restartCurrentLxApp() {
        triggerCurrentLxAppAction("restart", reopenAfterAction: true)
    }

    public func cleanCacheAndRestartCurrentLxApp() {
        triggerCurrentLxAppAction("clean_cache_restart", reopenAfterAction: true)
    }

    public func closeCurrentLxAppFromCapsule() {
        // The close circle closes the current lxapp — never the runner app
        // (quitting stays on the red dot). A covered lxapp is revealed by the
        // didClose handler; the home lxapp's close clears its stack to home.
        triggerCurrentLxAppAction("close", reopenAfterAction: false)
    }

    private func triggerCurrentLxAppAction(_ action: String, reopenAfterAction: Bool) {
        guard let current = currentOpenApp() else {
            os_log("Runner ignored lxapp action without current app: %@", log: Self.log, type: .info, action)
            return
        }

        let shouldReopenPhoneHost = reopenAfterAction && windowController?.appId == current.appId
        if shouldReopenPhoneHost {
            pendingPhoneLifecycleReopens[current.appId] = current
        }

        let handled = onLxappEvent(current.appId, LxAppUiEventType.CapsuleClick, action)
        os_log(
            "Runner lxapp action=%@ appId=%@ handled=%{public}@",
            log: Self.log,
            type: .info,
            action,
            current.appId,
            handled ? "true" : "false"
        )

        guard handled else {
            // The runtime rejected the action: drop any pending markers so a later
            // real close isn't mistaken for this (never-happened) restart.
            pendingPhoneLifecycleReopens.removeValue(forKey: current.appId)
            return
        }

        if reopenAfterAction && !shouldReopenPhoneHost {
            // Surface-shell restart: stand down (the runtime's recreate re-attaches);
            // mark it so `.didClose` stands down too.
            pendingSurfaceLifecycleReopens.insert(current.appId)
        }
    }

    private func reopenCurrentAppAfterLifecycleAction(
        _ current: (appId: String, path: String, sessionId: UInt64)
    ) {
        Task { @MainActor [weak self] in
            guard let self else { return }
            let deadline = Date().addingTimeInterval(3.0)
            while Date() < deadline {
                if let activeSession = RunnerSupport.Runtime.sessionId(for: current.appId),
                   activeSession > 0,
                   activeSession != current.sessionId,
                   (self.windowController?.appId == current.appId || self.surfaceShellHost?.appId == current.appId),
                   !self.phoneRestartReloadPending.contains(current.appId) {
                    return
                }

                let sessionId = getLxAppSessionId(current.appId)
                if sessionId > 0, sessionId != current.sessionId {
                    self.openLxApp(appId: current.appId, path: "")
                    return
                }

                try? await Task.sleep(nanoseconds: 50_000_000)
            }
            self.openLxApp(appId: current.appId, path: "")
        }
    }

    public func restartRunner() {
        let configuration = NSWorkspace.OpenConfiguration()
        // The new instance takes this one's place: in front only if this one is.
        let active = NSApp.isActive
        configuration.activates = active
        configuration.createsNewApplicationInstance = true
        var environment = ProcessInfo.processInfo.environment
        environment["LINGXIA_LAUNCH_INACTIVE"] = active ? nil : "1"
        configuration.environment = environment
        let log = Self.log

        NSWorkspace.shared.openApplication(
            at: Bundle.main.bundleURL,
            configuration: configuration
        ) { _, error in
            Task { @MainActor in
                if let error {
                    os_log("Failed to restart LingXia Runner: %@", log: log, type: .error, error.localizedDescription)
                    return
                }
                NSApp.terminate(nil)
            }
        }
    }

    func handleWindowClosed(_ controller: SimulatorWindowController) {
        if !controller.preservesWebTargetOnClose,
           let tabId = controller.webTargetTabId,
           webTarget?.tabId == tabId {
            webTarget = nil
            surfaceShellHost?.shell.window?.close()
            surfaceShellHost = nil
        }
        if windowController === controller {
            windowController = nil
        }
    }

    func discardSession(appId: String, sessionId: UInt64) {
        _ = controller?.discardSession(appId: appId, sessionId: sessionId)
    }

    private func switchToSurfaceShellHost(device: MobileDeviceSize) {
        guard let current = currentOpenApp() else {
            surfaceShellHost?.applyDevice(device)
            return
        }
        // Bring the whole phone lxapp stack over, bottom first — the shell's
        // sidebar switcher lists every open lxapp, with current active last.
        let suspended = suspendedPhoneControllers
        suspendedPhoneControllers.removeAll()
        for controller in suspended {
            let appId = controller.appId
            let path = controller.currentPath
            let sessionId = RunnerSupport.Runtime.sessionId(for: appId) ?? 0
            controller.detachForHostSwitch()
            if sessionId > 0 {
                openInSurfaceShell(appId: appId, path: path, sessionId: sessionId)
            }
        }
        openInSurfaceShell(
            appId: current.appId,
            path: current.path,
            sessionId: current.sessionId,
            movesAsides: true
        )
    }

    private func switchWebTargetToSurfaceShell(
        _ target: RunnerWebTarget,
        device: MobileDeviceSize
    ) {
        openWebInSurfaceShell(target, device: device)
    }

    private func switchWebTargetToPhone(
        _ target: RunnerWebTarget,
        device: MobileDeviceSize
    ) {
        openWebInPhoneSimulator(target, device: device)
    }

    private func switchToPhoneSimulatorHost(device: MobileDeviceSize) {
        guard let current = currentOpenApp() else {
            windowController?.applyDeviceChange(device)
            if let controller {
                Lingxia.activate(controller: controller)
            }
            installRunnerOpenURLHandler()
            return
        }

        surfaceShellHost?.hideForHostSwitch()
        openInPhoneSimulator(
            appId: current.appId,
            path: current.path,
            sessionId: current.sessionId
        )
        // The side panel's live pages follow the lxapp onto the phone.
        if let shell = surfaceShellHost?.shell {
            RunnerSupport.SurfaceShell.moveAsides(shell, intoPhone: true)
        }
    }

    private func currentOpenApp() -> (appId: String, path: String, sessionId: UInt64)? {
        if let windowController,
           let sessionId = RunnerSupport.Runtime.sessionId(for: windowController.appId),
           sessionId > 0 {
            return (
                windowController.appId,
                runtimePath(for: windowController.appId, fallback: windowController.currentPath),
                sessionId
            )
        }

        if surfaceShellHost != nil {
            // The shell closes/switches tabs on its own (sidebar ×, chrome),
            // without a controller didClose — the host's cached appId can point
            // at a closed lxapp. The runtime nav stack is the authority.
            let current = getCurrentLxApp()
            let appId = current.appid.toString()
            if !appId.isEmpty, current.session_id > 0 {
                return (appId, current.path.toString(), current.session_id)
            }
        }

        if let appId = RunnerSupport.Runtime.currentAppId(),
           let sessionId = RunnerSupport.Runtime.sessionId(for: appId),
           sessionId > 0 {
            return (appId, RunnerSupport.Runtime.currentPath(), sessionId)
        }

        return nil
    }
}
