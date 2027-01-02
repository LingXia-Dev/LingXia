import Foundation
import AVFoundation
import CoreLocation
import Darwin
import OSLog
import Photos
#if !LINGXIA_NO_WEBVIEW
import WebKit
#endif
import CLingXiaRustAPI
import CLingXiaSwiftAPI

#if os(iOS)
import UIKit
import UserNotifications
#elseif os(macOS)
import AppKit
import ServiceManagement
#endif

private let lxAppFFILog = OSLog(subsystem: "LingXia", category: "LxAppFFI")

/// In-app tab id produced by `openUrl`, scoped to the calling Rust thread.
/// `AppRuntime` is callable concurrently, so a process-wide slot could let one
/// request take another request's tab id.
private enum OpenedUrlTabSlot {
    private static let key = "app.lingxia.opened-url-tab-id"

    static func clear() {
        Thread.current.threadDictionary.removeObject(forKey: key)
    }

    static func store(_ tabId: String) {
        Thread.current.threadDictionary[key] = tabId
    }

    static func take() -> String {
        let tabId = Thread.current.threadDictionary[key] as? String ?? ""
        clear()
        return tabId
    }
}

/// FFI callbacks dispatched from Rust via the generated bridge.
extension LxApp {

    nonisolated static func displayLanguageChanged() {
        DispatchQueue.main.async {
            NotificationCenter.default.post(
                name: Lingxia.displayLanguageDidChangeNotification,
                object: nil
            )
        }
    }

    /// Every Rust `watch_foreground` callback for the background transition
    /// that took this token has returned. macOS never takes one.
    nonisolated static func endBackgroundGrace(token: UInt64) {
        #if os(iOS)
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                HostBackgroundGrace.end(token)
            }
        }
        #endif
    }

    nonisolated static func lxappRegistryChanged() {
        DispatchQueue.main.async {
            NotificationCenter.default.post(
                name: Lingxia.lxAppRegistryDidChangeNotification,
                object: nil
            )
        }
    }

    nonisolated static func hostRolesChanged() {
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                LxAppAppearanceRegistry.layFloors()
                #if os(macOS)
                LxAppHostTheme.reapplyEverywhere()
                LxAppSurface.updateGrounds()
                #else
                HostRole.reapplyEverywhere()
                #endif
            }
        }
    }

    nonisolated static func openExternalUrlString(_ urlString: String) -> Bool {
        guard let url = URL(string: urlString) else { return false }
        #if os(iOS)
        DispatchQueue.main.async {
            UIApplication.shared.open(url, options: [:], completionHandler: nil)
        }
        return true
        #elseif os(macOS)
        return NSWorkspace.shared.open(url)
        #else
        return false
        #endif
    }

    nonisolated static func openLxApp(
        appid: RustStr,
        webtag: RustStr,
        session_id: UInt64,
        presentation: Int32,
        panel_id: RustStr
    ) -> Bool {
        let appIdString = appid.toString()
        let webtagString = webtag.toString()
        let panelIdString = panel_id.toString()
        guard session_id > 0 else { return false }

        return executeOnMain {
            guard let page = WebViewManager.page(appId: appIdString, webtag: webtagString) else {
                LXLog.error("openLxApp: no page for \(webtagString)", category: "LxAppFFI")
                return false
            }
            let pathString = page.path
            if let controller = LxAppActiveHost.controllerForOpen(appId: appIdString, presentation: presentation) {
                let openPresentation: LxAppOpenPresentation
                switch presentation {
                case 1: openPresentation = .panel
                case 2: openPresentation = .sheet
                default: openPresentation = .normal
                }
                let request = LxAppOpenRequest(
                    appId: appIdString,
                    path: pathString,
                    presentation: openPresentation,
                    panelId: panelIdString.isEmpty ? nil : panelIdString
                )
                if controller.hasInterceptors {
                    Task { @MainActor in
                        _ = await controller.handleOpen(
                            appId: appIdString,
                            path: pathString,
                            pageInstanceId: page.pageInstanceId,
                            sessionId: session_id,
                            presentation: openPresentation,
                            panelId: panelIdString
                        )
                    }
                    return true
                }
                do {
                    _ = try controller.openSync(
                        request,
                        sessionId: session_id,
                        pageInstanceId: page.pageInstanceId
                    )
                    return true
                } catch {
                    LXLog.error(
                        "openLxApp rejected by active controller for \(appIdString) path=\(pathString)",
                        category: "LxAppFFI",
                        error: error
                    )
                    return false
                }
            } else {
                return LxAppCore.executeOpenLxApp(
                    appId: appIdString,
                    path: pathString,
                    sessionId: session_id,
                    presentation: presentation,
                    panelId: panelIdString,
                    pageInstanceId: page.pageInstanceId
                ) != nil
            }
        }
    }

    nonisolated static func closeLxApp(appid: RustStr, session_id: UInt64) -> Bool {
        let appIdString = appid.toString()
        guard session_id > 0 else { return false }

        return executeOnMain {
            if let controller = LxAppActiveHost.controllerForClose(appId: appIdString, sessionId: session_id) {
                Task { @MainActor in
                    _ = await controller.handleClose(appId: appIdString, sessionId: session_id)
                }
            } else {
                #if os(iOS)
                return iOSLxApp.closeLxApp(appId: appIdString, sessionId: session_id)
                #elseif os(macOS)
                // Production macOS hosts activate a shell but no controller, so the
                // runtime-driven close must route to the active shell — otherwise an
                // lxapp restart's close-wait times out and the shell keeps stale state.
                LxAppActiveHost.activeShell?.handleRuntimeClose(
                    appId: appIdString, sessionId: session_id)
                #endif
            }
            return true
        }
    }

    nonisolated static func presentSurface(
        id: RustStr,
        appid: RustStr,
        owner_session_id: UInt64,
        content: Int32,
        webtag: RustStr,
        url: RustStr,
        kind: Int32,
        width: Double,
        height: Double,
        width_ratio: Double,
        height_ratio: Double,
        position: Int32,
        role: Int32,
        close_button: Bool,
        dismiss_on_outside: Bool,
        modal: Bool,
        browser_tab_id: RustStr,
        chrome: Int32
    ) -> Bool {
        let idString = id.toString()
        let browserTabId = browser_tab_id.toString()
        let appIdString = appid.toString()
        let webtagString = webtag.toString()
        let urlString = url.toString()
        guard !idString.isEmpty, !appIdString.isEmpty, owner_session_id > 0 else {
            LXLog.error(
                "presentSurface rejected invalid args id=\(idString) app=\(appIdString) session=\(owner_session_id)",
                category: "LxAppFFI"
            )
            return false
        }

        return executeOnMain {
            guard let surfaceContent = LxAppSurfaceContent(
                kind: content, appId: appIdString, webtag: webtagString, url: urlString)
            else {
                LXLog.error(
                    "presentSurface: no content for id=\(idString) app=\(appIdString) webtag=\(webtagString)",
                    category: "LxAppFFI"
                )
                return false
            }
            return LxAppSurface.present(
                id: idString,
                appId: appIdString,
                sessionId: owner_session_id,
                content: surfaceContent,
                kind: kind,
                width: width,
                height: height,
                widthRatio: width_ratio,
                heightRatio: height_ratio,
                position: position,
                role: role,
                closeButton: close_button,
                dismissOnOutside: dismiss_on_outside,
                modal: modal,
                browserTabId: browserTabId,
                chrome: chrome
            )
        }
    }

    /// One-shot intent published before an explicit lxapp main activation.
    /// The main-queue hop precedes the activation's own layout commit, so the
    /// reconciler observes the flag before deciding whether a covering
    /// browser tab may be replaced.
    nonisolated static func requestLxappMainActivation(appid: RustStr, newly_shown: Bool) {
        let appId = appid.toString()
        guard !appId.isEmpty else { return }
        dispatchOnMain {
            #if os(macOS)
            if LxAppMacAppUIRuntime.active?.activateTray(for: appId) == true { return }
            LxAppLayoutReconciler.requestLxappMainActivation(
                appId: appId, raiseHost: true, newlyShown: newly_shown)
            #endif
        }
    }

    /// Brings the app in front, its window back from the Dock or shown again after a close.
    nonisolated static func bringAppForward() {
        dispatchOnMain {
            #if os(macOS)
            LxAppActiveHost.activeShell?.comeForward()
            #endif
        }
    }

    /// Adaptive Surface Layout: the shared core derived a new window layout.
    nonisolated static func presentLayout(window_id: RustStr, layout_json: RustStr) -> Bool {
        let windowIdString = window_id.toString()
        let json = layout_json.toString()
        guard !windowIdString.isEmpty, !json.isEmpty else { return false }
        // Render-only: the graph commit discards the result, so hop instead of
        // blocking the caller (often a JS worker) on the main queue.
        dispatchOnMain {
            layoutPasses.submit((windowIdString, json), for: windowIdString) { windowId, json in
                #if os(macOS)
                _ = LxAppLayoutReconciler.reconcile(windowId: windowId, json: json)
                #elseif os(iOS)
                _ = LxAppLayoutReconcileriOS.reconcile(windowId: windowId, json: json)
                #else
                _ = (windowId, json)
                #endif
            }
        }
        return true
    }

    @MainActor private static let layoutPasses = LayoutPassQueue<String, (String, String)>(
        same: { planBody($0.1) == planBody($1.1) },
        onBound: { previous, next in
            LXLog.error(
                "layout passes kept committing new plans for window \(next.0); deferring the rest: \(planDifference(previous.1, next.1))",
                category: "LxAppFFI")
        })

    /// A plan without its sequence: two commits of the same layout compare equal.
    private static func planBody(_ json: String) -> String {
        json.replacingOccurrences(of: #""sequence":\s*\d+,?"#, with: "", options: .regularExpression)
    }

    /// Where two plans first differ, with a little context from each.
    private static func planDifference(_ a: String, _ b: String) -> String {
        let a = Array(planBody(a)), b = Array(planBody(b))
        let common = zip(a, b).prefix { $0 == $1 }.count
        guard common < max(a.count, b.count) else { return "identical apart from sequence" }
        let start = max(0, common - 40)
        let slice = { (chars: [Character]) in String(chars[min(start, chars.count)..<min(common + 80, chars.count)]) }
        return "at \(common): …\(slice(a))… → …\(slice(b))…"
    }

    /// Show or hide a host-declared top-level surface (e.g. the AI-chat panel or
    /// terminal). Empty `role` / `edge` values keep declaration defaults;
    /// otherwise they override this presentation. Returns `false` when there
    /// is no host shell to manage the surface, or when the request is invalid.
    nonisolated static func setManagedSurfaceVisible(
        id: RustStr,
        visible: Bool,
        role: RustStr,
        edge: RustStr
    ) -> Bool {
        let idString = id.toString()
        let roleString = role.toString()
        let edgeString = edge.toString()
        guard !idString.isEmpty else { return false }
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            return LxAppDeclaredSurfaceVisibilityRouter.setVisible(
                in: runtime,
                id: idString,
                visible: visible,
                role: roleString.isEmpty ? nil : roleString,
                edge: edgeString.isEmpty ? nil : edgeString
            )
            #else
            _ = visible
            return false
            #endif
        }
    }

    nonisolated static func openManagedNativeSurface(
        id: RustStr,
        capability: RustStr,
        instance_key: RustStr,
        role: RustStr,
        edge: RustStr
    ) -> Bool {
        let idString = id.toString()
        let capabilityString = capability.toString()
        let instanceKeyString = instance_key.toString()
        let roleString = role.toString()
        let edgeString = edge.toString()
        guard !idString.isEmpty, !capabilityString.isEmpty else { return false }
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            return runtime.openManagedNativeSurface(
                id: idString,
                capability: capabilityString,
                instanceKey: instanceKeyString.isEmpty ? nil : instanceKeyString,
                role: roleString,
                edge: edgeString.isEmpty ? nil : edgeString
            )
            #else
            return false
            #endif
        }
    }

    nonisolated static func destroyManagedSurface(id: RustStr, role: RustStr) -> Bool {
        let idString = id.toString()
        let roleString = role.toString()
        guard !idString.isEmpty else { return false }
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            return runtime.destroyManagedSurface(
                id: idString,
                role: roleString.isEmpty ? nil : roleString
            )
            #else
            return false
            #endif
        }
    }

    /// Flip a host-declared top-level surface's visibility. Returns `false` when
    /// there is no host shell, or when `id` is not a declared surface.
    nonisolated static func toggleManagedSurface(id: RustStr) -> Bool {
        let idString = id.toString()
        guard !idString.isEmpty else { return false }
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            return runtime.toggleManagedSurface(id: idString)
            #else
            return false
            #endif
        }
    }

    nonisolated static func closeSurface(id: RustStr, appid: RustStr, reason: RustStr) -> Bool {
        let idString = id.toString()
        let appIdString = appid.toString()
        let reasonString = reason.toString()
        guard !idString.isEmpty, !appIdString.isEmpty else { return false }

        return executeOnMain {
            LxAppSurface.close(id: idString, appId: appIdString, reason: reasonString)
        }
    }

    nonisolated static func showSurface(id: RustStr, appid: RustStr) -> Bool {
        let idString = id.toString()
        let appIdString = appid.toString()
        guard !idString.isEmpty, !appIdString.isEmpty else { return false }

        return executeOnMain {
            LxAppSurface.show(id: idString, appId: appIdString)
        }
    }

    nonisolated static func hideSurface(id: RustStr, appid: RustStr) -> Bool {
        let idString = id.toString()
        let appIdString = appid.toString()
        guard !idString.isEmpty, !appIdString.isEmpty else { return false }

        return executeOnMain {
            LxAppSurface.hide(id: idString, appId: appIdString)
        }
    }

    nonisolated static func exitApp() -> Bool {
        return executeOnMain {
            #if os(macOS)
            // Not inside this block: quitting may ask the user, and the main queue would stand still
            // until they answer.
            RunLoop.main.perform {
                MainActor.assumeIsolated { NSApp.terminate(nil) }
            }
            return true
            #elseif os(iOS)
            DispatchQueue.main.async {
                Darwin.exit(0)
            }
            return true
            #else
            return false
            #endif
        }
    }

    nonisolated static func setTrayBadge(text: RustStr) -> Bool {
        let value = text.toString()
        return executeOnMain {
            #if os(macOS)
            // A host whose tray never materialised has nothing to badge, so the
            // controller's answer is the one that travels back.
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            return runtime.setTrayBadge(value.isEmpty ? nil : value)
            #else
            return true
            #endif
        }
    }

    nonisolated static func setSidebarActions(items_json: RustStr) -> Bool {
        let json = items_json.toString()
        // Delivered to the shell, not to the AppUI runtime: the sidebar is the
        // shell's, and a host that builds a shell without an AppUI bundle (the
        // Runner) used to drop every declaration while showing the sidebar.
        //
        // Render-only (the Rust caller discards the result): hop instead of
        // blocking a JS worker on the main queue — during a synchronous open
        // the main thread is itself waiting on that worker, so a synchronous
        // wait here deadlocks startup.
        dispatchOnMain {
            #if os(macOS)
            LxAppActiveHost.activeShell?.setRuntimeSidebarActions(json)
            #endif
        }
        return true
    }

    nonisolated static func setShellPins(items_json: RustStr) -> Bool {
        let json = items_json.toString()
        // Same routing and the same async-hop rationale as setSidebarActions.
        dispatchOnMain {
            #if os(macOS)
            LxAppActiveHost.activeShell?.updateShellPins(json)
            #endif
        }
        return true
    }

    nonisolated static func setTrayIcon(icon: RustStr) -> Bool {
        let value = icon.toString()
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            return runtime.setTrayIcon(value)
            #else
            return true
            #endif
        }
    }

    nonisolated static func setTrayTitle(text: RustStr) -> Bool {
        let value = text.toString()
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            runtime.setTrayTitle(value.isEmpty ? nil : value)
            return true
            #else
            return true
            #endif
        }
    }

    nonisolated static func setTrayMenu(items_json: RustStr) -> Bool {
        let value = items_json.toString()
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            runtime.setTrayMenu(value)
            return true
            #else
            return true
            #endif
        }
    }

    nonisolated static func setTrayVisible(visible: Bool) -> Bool {
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            runtime.setTrayVisible(visible)
            return true
            #else
            return true
            #endif
        }
    }

    nonisolated static func setTrayClickIntercept(intercept: Bool) -> Bool {
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            runtime.setTrayClickIntercept(intercept)
            return true
            #else
            return true
            #endif
        }
    }

    nonisolated static func setAppBadge(text: RustStr) -> Bool {
        let value = text.toString()
        #if os(macOS)
        // Writing the label always succeeds and always reaches LaunchServices.
        // Whether the Dock then draws it is a separate question the caller
        // answers, because only it knows whether this host registered with
        // Notification Center.
        return executeOnMain {
            NSApp.dockTile.badgeLabel = value.isEmpty ? nil : value
            // The control-session indicator installs a custom `contentView`,
            // and the Dock caches a tile that has one: without this the label
            // changes and the picture does not.
            NSApp.dockTile.display()
            return true
        }
        #elseif os(iOS)
        // The home-screen badge belongs to the notification system, so it
        // takes a count and only with `.badge` authorization. Rust rejects a
        // non-numeric value before we get here; an empty string clears.
        guard let count = value.isEmpty ? 0 : Int(value) else { return false }
        if #available(iOS 17.0, *) {
            return setNotificationBadgeCount(count)
        }
        return executeOnMain {
            UIApplication.shared.applicationIconBadgeNumber = count
            return true
        }
        #else
        return false
        #endif
    }

    #if os(iOS)
    /// `setBadgeCount` reports refusal through its completion handler, which is
    /// the only way to tell "painted" from "never authorised".
    @available(iOS 17.0, *)
    nonisolated private static func setNotificationBadgeCount(_ count: Int) -> Bool {
        let failed = NSLock()
        nonisolated(unsafe) var rejected = false
        let semaphore = DispatchSemaphore(value: 0)
        UNUserNotificationCenter.current().setBadgeCount(count) { error in
            failed.lock()
            rejected = error != nil
            failed.unlock()
            semaphore.signal()
        }
        if semaphore.wait(timeout: .now() + 5) == .timedOut {
            return false
        }
        failed.lock()
        defer { failed.unlock() }
        return !rejected
    }
    #endif

    // Launch-at-startup via the login-item registration of the main app
    // bundle. SMAppService is macOS 13+; older shells report unsupported (-1 /
    // false) and Rust surfaces that as an error. No main-thread hop: the calls
    // are thread-safe and register() can block briefly.

    nonisolated static func autostartIsSupported() -> Bool {
        #if os(macOS)
        if #available(macOS 13.0, *) {
            return true
        }
        #endif
        return false
    }

    /// 1 = enabled, 0 = disabled, -1 = unsupported on this shell.
    nonisolated static func autostartIsEnabled() -> Int32 {
        #if os(macOS)
        if #available(macOS 13.0, *) {
            return SMAppService.mainApp.status == .enabled ? 1 : 0
        }
        return -1
        #else
        return -1
        #endif
    }

    nonisolated static func notificationPermission() -> String {
        MacLocalNotification.permission()
    }

    nonisolated static func notificationRequestPermission() -> String {
        MacLocalNotification.requestPermission()
    }

    nonisolated static func devicePermission(name: RustStr) -> String {
        switch name.toString() {
        case "camera":
            switch AVCaptureDevice.authorizationStatus(for: .video) {
            case .authorized: return "granted"
            case .notDetermined: return "default"
            default: return "denied"
            }
        case "microphone":
            switch AVCaptureDevice.authorizationStatus(for: .audio) {
            case .authorized: return "granted"
            case .notDetermined: return "default"
            default: return "denied"
            }
        case "photos":
            let status: PHAuthorizationStatus
            if #available(iOS 14, macOS 11, *) {
                status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
            } else {
                status = PHPhotoLibrary.authorizationStatus()
            }
            switch status {
            case .authorized, .limited: return "granted"
            case .notDetermined: return "default"
            default: return "denied"
            }
        case "location":
            let status = CLLocationManager().authorizationStatus
            switch status {
            case .authorizedAlways, .authorizedWhenInUse: return "granted"
            case .notDetermined: return "default"
            default: return "denied"
            }
        default:
            return "denied"
        }
    }

    private final class PermBox: @unchecked Sendable {
        var granted = false
    }

    nonisolated static func deviceRequestPermission(name: RustStr) -> String {
        guard !Thread.isMainThread else { return "denied" }
        let perm = name.toString()
        switch perm {
        case "camera":
            guard Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil else {
                return "error:missing NSCameraUsageDescription in Info.plist"
            }
            #if os(iOS)
            guard let ok = PermissionGates.blocking(timeout: .now() + 60, { done in
                PermissionManager.ensureCameraAccess(for: .camera, completion: done)
            }) else { return "timeout" }
            return ok ? "granted" : devicePermission(name: name)
            #else
            let status = AVCaptureDevice.authorizationStatus(for: .video)
            if status == .authorized { return "granted" }
            if status != .notDetermined { return "denied" }
            let sem = DispatchSemaphore(value: 0)
            let box = PermBox()
            AVCaptureDevice.requestAccess(for: .video) { ok in
                box.granted = ok
                sem.signal()
            }
            if sem.wait(timeout: .now() + 60) == .timedOut { return "timeout" }
            return box.granted ? "granted" : "denied"
            #endif
        case "microphone":
            guard Bundle.main.object(forInfoDictionaryKey: "NSMicrophoneUsageDescription") != nil else {
                return "error:missing NSMicrophoneUsageDescription in Info.plist"
            }
            #if os(iOS)
            guard let ok = PermissionGates.blocking(timeout: .now() + 60, { done in
                PermissionManager.ensureMicrophoneAccess(for: .microphone, completion: done)
            }) else { return "timeout" }
            return ok ? "granted" : devicePermission(name: name)
            #else
            let status = AVCaptureDevice.authorizationStatus(for: .audio)
            if status == .authorized { return "granted" }
            if status != .notDetermined { return "denied" }
            let sem = DispatchSemaphore(value: 0)
            let box = PermBox()
            AVCaptureDevice.requestAccess(for: .audio) { ok in
                box.granted = ok
                sem.signal()
            }
            if sem.wait(timeout: .now() + 60) == .timedOut { return "timeout" }
            return box.granted ? "granted" : "denied"
            #endif
        case "photos":
            guard Bundle.main.object(forInfoDictionaryKey: "NSPhotoLibraryUsageDescription") != nil else {
                return "error:missing NSPhotoLibraryUsageDescription in Info.plist"
            }
            #if os(iOS)
            guard let ok = PermissionGates.blocking(timeout: .now() + 60, { done in
                PermissionManager.ensurePhotoLibraryAccess(completion: done)
            }) else { return "timeout" }
            return ok ? "granted" : devicePermission(name: name)
            #else
            let current: PHAuthorizationStatus
            if #available(iOS 14, macOS 11, *) {
                current = PHPhotoLibrary.authorizationStatus(for: .readWrite)
            } else {
                current = PHPhotoLibrary.authorizationStatus()
            }
            if current == .authorized || current == .limited { return "granted" }
            if current != .notDetermined { return "denied" }
            let sem = DispatchSemaphore(value: 0)
            let box = PermBox()
            if #available(iOS 14, macOS 11, *) {
                PHPhotoLibrary.requestAuthorization(for: .readWrite) { next in
                    box.granted = (next == .authorized || next == .limited)
                    sem.signal()
                }
            } else {
                PHPhotoLibrary.requestAuthorization { next in
                    box.granted = (next == .authorized)
                    sem.signal()
                }
            }
            if sem.wait(timeout: .now() + 60) == .timedOut { return "timeout" }
            return box.granted ? "granted" : "denied"
            #endif
        case "location":
            #if os(iOS)
            guard let ok = PermissionGates.blocking(timeout: .now() + 60, { done in
                PermissionManager.ensureLocationWhenInUseAccess(for: .location, completion: done)
            }) else { return "timeout" }
            return ok ? "granted" : devicePermission(name: name)
            #elseif os(macOS)
            let sem = DispatchSemaphore(value: 0)
            let box = PermBox()
            Task { @MainActor in
                PermissionManager.ensureLocationWhenInUseAccess { ok in
                    box.granted = ok
                    sem.signal()
                }
            }
            if sem.wait(timeout: .now() + 60) == .timedOut { return "timeout" }
            return box.granted ? "granted" : "denied"
            #else
            return "denied"
            #endif
        default:
            return "denied"
        }
    }

    /// The system page where the person changes `name`: this app's own on iOS, the privacy pane on macOS.
    nonisolated static func openPermissionSettings(name: RustStr) -> Bool {
        let name = name.toString()
        #if os(iOS)
        var address = UIApplication.openSettingsURLString
        if name == "notifications", #available(iOS 16.0, *) {
            address = UIApplication.openNotificationSettingsURLString
        }
        guard let url = URL(string: address) else { return false }
        return PermissionGates.blocking(timeout: .now() + 10, { done in
            UIApplication.shared.open(url) { done($0) }
        }) ?? false
        #else
        let pane = switch name {
        case "microphone": "com.apple.preference.security?Privacy_Microphone"
        case "camera": "com.apple.preference.security?Privacy_Camera"
        case "photos": "com.apple.preference.security?Privacy_Photos"
        case "location": "com.apple.preference.security?Privacy_LocationServices"
        default: "com.apple.preference.notifications"
        }
        guard let url = URL(string: "x-apple.systempreferences:\(pane)") else { return false }
        return NSWorkspace.shared.open(url)
        #endif
    }

    /// Runs the host permission gate and the add-only Photos prompt; blocks a
    /// background thread until they finish.
    nonisolated static func requestPhotoAddAccess() -> Bool {
        #if os(iOS)
        return PermissionGates.blocking { done in
            PermissionManager.ensurePhotoAccess(.addOnly, feature: .saveMedia, completion: done)
        } ?? false
        #else
        return false
        #endif
    }

    /// Runs the host permission gate and the when-in-use location prompt;
    /// blocks a background thread until they finish. iOS only.
    nonisolated static func requestLocationAccess() -> Bool {
        #if os(iOS)
        return PermissionGates.blocking { done in
            PermissionManager.ensureLocationWhenInUseAccess(for: .location, completion: done)
        } ?? false
        #else
        return false
        #endif
    }

    nonisolated static func notificationShow(
        id: RustStr,
        title: RustStr,
        body: RustStr,
        activation_token: RustStr,
        deliver_at_ms: Int64,
        silent: Bool,
        post_when_frontmost: Bool
    ) -> String {
        MacLocalNotification.show(
            id: id.toString(),
            title: title.toString(),
            body: body.toString(),
            activationToken: activation_token.toString(),
            deliverAtMs: deliver_at_ms,
            silent: silent,
            postWhenFrontmost: post_when_frontmost
        )
    }

    nonisolated static func notificationCancel(id: RustStr) -> Bool {
        MacLocalNotification.cancel(id: id.toString())
    }

    nonisolated static func notificationCancelAll() -> Bool {
        MacLocalNotification.cancelAll()
    }

    nonisolated static func notificationLastError() -> String {
        MacLocalNotification.takeLastError()
    }

    nonisolated static func autostartSetEnabled(enabled: Bool) -> Bool {
        #if os(macOS)
        if #available(macOS 13.0, *) {
            let service = SMAppService.mainApp
            do {
                switch (enabled, service.status) {
                case (true, .enabled), (false, .notFound), (false, .notRegistered):
                    // Already in the requested state; register()/unregister()
                    // would throw here, so idempotence has to be explicit.
                    break
                case (true, .requiresApproval):
                    // Registered but switched off by the user in System
                    // Settings; a plain register() throws. Re-registering from
                    // scratch prompts approval again.
                    try? service.unregister()
                    try service.register()
                case (true, _):
                    try service.register()
                case (false, _):
                    try service.unregister()
                }
                return true
            } catch {
                LXLog.error("autostart update failed", category: "LxAppFFI", error: error)
                return false
            }
        }
        return false
        #else
        return false
        #endif
    }

    /// Show the host-update prompt. On macOS this is the sidebar callout / notes
    /// card (store channel included). On iOS it is the store-listing alert.
    /// `info_json` carries version, notes, and `openStore`.
    /// Returns `true` when a UI was shown; `false` tells Rust to fall back.
    nonisolated static func notifyAppUpdateReady(info_json: RustStr) -> Bool {
        let infoJSON = info_json.toString()
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            runtime.presentHostUpdateReady(infoJSON: infoJSON)
            return true
            #elseif os(iOS)
            return presentIOSStoreUpdate(infoJSON: infoJSON)
            #else
            _ = infoJSON
            return false
            #endif
        }
    }

    #if os(iOS)
    @MainActor
    private static func presentIOSStoreUpdate(infoJSON: String) -> Bool {
        guard let data = infoJSON.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              (obj["openStore"] as? Bool) == true,
              let urlString = obj["storeUrl"] as? String,
              let url = URL(string: urlString), !urlString.isEmpty
        else {
            return false
        }
        guard let windowScene = UIApplication.shared.connectedScenes.first as? UIWindowScene,
              let window = windowScene.windows.first(where: { $0.isKeyWindow }) ?? windowScene.windows.first,
              let root = window.rootViewController
        else {
            return false
        }
        var top = root
        while let presented = top.presentedViewController {
            top = presented
        }
        let title = L10n.string("lx_update_card_title")
        let version = (obj["version"] as? String) ?? ""
        let notes = (obj["releaseNotes"] as? [Any])?
            .compactMap { ($0 as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
            .joined(separator: "\n") ?? ""
        let message = [version.isEmpty ? nil : L10n.string("lx_update_card_version", version), notes]
            .compactMap { $0 }
            .filter { !$0.isEmpty }
            .joined(separator: "\n\n")
        let alert = UIAlertController(
            title: title,
            message: message.isEmpty ? nil : message,
            preferredStyle: .alert)
        alert.addAction(HostChrome.alertAction(title: L10n.string("lx_update_card_later"), style: .cancel))
        alert.addAction(HostChrome.alertAction(title: L10n.string("lx_update_card_open_store"), style: .default) {
            UIApplication.shared.open(url, options: [:], completionHandler: nil)
        })
        top.present(alert, animated: true)
        return true
    }
    #endif

    nonisolated static func setControlSessionIndicator(visible: Bool) -> Bool {
        return executeOnMain {
            #if os(macOS)
            guard let runtime = LxAppMacAppUIRuntime.active else { return false }
            if visible {
                runtime.shell.presentControlSessionIndicator()
            } else {
                runtime.shell.dismissControlSessionIndicator()
            }
            return true
            #else
            _ = visible
            return false
            #endif
        }
    }

    nonisolated static func desktopBannerShow(
        id: RustStr,
        title: RustStr,
        body: RustStr,
        actions_json: RustStr,
        background: RustStr,
        dismissible: Bool,
        source_name: RustStr,
        source_icon_path: RustStr
    ) -> Bool {
        let id = id.toString()
        let title = title.toString()
        let body = body.toString()
        let actionsJSON = actions_json.toString()
        let background = background.toString()
        let sourceName = source_name.toString()
        let sourceIconPath = source_icon_path.toString()
        return executeOnMain {
            #if os(macOS)
            DesktopBannerController.shared.show(
                id: id,
                title: title,
                body: body,
                actionsJSON: actionsJSON,
                background: background,
                dismissible: dismissible,
                sourceName: sourceName,
                sourceIconPath: sourceIconPath
            )
            return true
            #else
            _ = (id, title, body, actionsJSON, background, dismissible, sourceName, sourceIconPath)
            return false
            #endif
        }
    }

    nonisolated static func desktopBannerHide() -> Bool {
        return executeOnMain {
            #if os(macOS)
            DesktopBannerController.shared.hide()
            return true
            #else
            return false
            #endif
        }
    }

    nonisolated static func navigate(appid: RustStr, webtag: RustStr, animation_type: Int32) -> Bool {
        let appIdString = appid.toString()
        let webtagString = webtag.toString()

        let animationType: LxAppAnimation
        switch animation_type {
        case 1: animationType = .push
        case 2: animationType = .pop
        default: animationType = .none
        }

        return executeOnMain {
            guard let page = WebViewManager.page(appId: appIdString, webtag: webtagString) else {
                // The runtime says whether this is a failure: a page a later navigation
                // retired on the way here is not one, and it logs a real one itself.
                LXLog.debug("navigate: no page for \(webtagString)", category: "LxAppFFI")
                return false
            }
            if let controller = LxAppActiveHost.activeController,
               let session = controller.session(forAppId: appIdString) {
                return controller.navigateReturningSuccess(LxAppNavigateRequest(
                    sessionId: session.id,
                    path: page.path,
                    pageInstanceId: page.pageInstanceId,
                    animation: animationType
                ))
            } else {
                return LxAppPlatform.navigate(
                    appId: appIdString,
                    path: page.path,
                    pageInstanceId: page.pageInstanceId,
                    animationType: animationType
                )
            }
        }
    }

    nonisolated static func updateTabBarUI(appid: RustStr) -> Bool {
        let appIdString = appid.toString()
        return executeOnMain {
            NotificationCenter.default.post(name: .tabBarStateChanged, object: appIdString)
            return true
        }
    }

    /// Registers a completion waiter before posting the asynchronous update.
    nonisolated static func updateTabBarUIAsync(appid: RustStr, callback_id: UInt64) {
        let appIdString = appid.toString()
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                TabBarUpdateWaiters.add(appIdString, callback_id)
            }
            NotificationCenter.default.post(name: .tabBarStateChanged, object: appIdString)
        }
    }

    nonisolated static func updateNavBarUI(appid: RustStr) -> Bool {
        let appIdString = appid.toString()
        return executeOnMain {
            NavigationBarStateManager.shared.refreshState(for: appIdString)
            // Mirror updateTabBarUI: notify imperative hosts (e.g. the runner's
            // AppKit navbar) so they re-render. Without this the runner's navbar
            // stays on its stale init state — the page instance (and thus the
            // real title) doesn't exist yet when the navbar is first applied.
            NotificationCenter.default.post(name: .navBarStateChanged, object: appIdString)
            return true
        }
    }

    nonisolated static func hostAppearanceDark() -> Bool {
        executeOnMain { LxAppAppearanceRegistry.hostIsDark() }
    }

    /// 0 follows the system, 1 pins light, 2 pins dark.
    nonisolated static func setHostColorMode(mode: Int32) {
        let dark: Bool? = mode == 1 ? false : (mode == 2 ? true : nil)
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                LxAppAppearanceRegistry.setHostColorMode(dark: dark)
            }
        }
    }

    /// Runtime signal: the page an `awaitPageWebView` call waits for has its
    /// WebView, or never will.
    nonisolated static func pageWebViewReady(callback_id: UInt64, ready: Bool) {
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                WebViewManager.pageWebViewReady(callbackId: callback_id, ready: ready)
            }
        }
    }

    nonisolated static func initialHomeFailed() {
        DispatchQueue.main.async {
            LxAppActiveHost.initialHomeFailed()
        }
    }

    /// The opening page drew or showed recovery.
    nonisolated static func onHomeFirstReady() {
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                LingXiaSplashOverlay.notifyHomeReady()
            }
        }
    }

    /// Runtime signal: the home page is ready, and the host has a campaign to
    /// show before the launch layer lifts.
    nonisolated static func showSplashCampaign(image_path: RustStr, duration_ms: UInt32) {
        let path = image_path.toString()
        let durationMs = duration_ms
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                LingXiaSplashOverlay.showCampaign(path: path, durationMs: durationMs)
            }
        }
    }

    nonisolated static func applyAppearance(appid: RustStr, dark: Bool) -> Bool {
        let appIdString = appid.toString()
        return executeOnMain {
            LxAppAppearanceRegistry.set(appId: appIdString, dark: dark)
            return true
        }
    }

    nonisolated static func clearAppearance(appid: RustStr) {
        let appIdString = appid.toString()
        executeOnMain {
            LxAppAppearanceRegistry.clear(appId: appIdString)
        }
    }

    nonisolated static func updateOrientationUI(appid: RustStr) -> Bool {
        let appIdString = appid.toString()
        return executeOnMain {
            #if os(iOS)
            guard let instance = iOSLxApp.getInstanceUnsafe(),
                  let manager = instance.currentLxAppManager else {
                return false
            }
            return manager.applyOrientationFromRuntime(for: appIdString)
            #else
            return true
            #endif
        }
    }

    nonisolated static func openUrl(
        owner_appid: RustStr,
        owner_session_id: UInt64,
        url: RustStr,
        target: Int32
    ) -> Bool {
        OpenedUrlTabSlot.clear()
        let ownerAppId = owner_appid.toString()
        let urlString = url.toString()
        let openTarget = OpenURLTarget(rawValue: target) ?? .external
        os_log(
            "openURL owner=%{public}@ session=%{public}llu target=%{public}d resolvedTarget=%{public}@ url=%{private}@",
            log: lxAppFFILog,
            type: .info,
            ownerAppId,
            owner_session_id,
            target,
            String(describing: openTarget),
            LXLog.loggableURL(urlString)
        )

        if let handler = LxApp.openUrlHandler {
            switch executeOnMain({ handler(ownerAppId, owner_session_id, urlString, openTarget) }) {
            case .handled(let accepted):
                os_log("openURL handled by custom handler accepted=%{public}@", log: lxAppFFILog, type: .info, String(accepted))
                return accepted
            case .useDefault:
                break
            }
        }

        guard openTarget == .selfTarget || openTarget == .newBrowserTab
            || openTarget == .asideBrowser else {
            return openExternalUrlString(urlString)
        }

        let browserEnabled = executeOnMain {
            (LxAppCore.capabilities & LxAppCore.capBrowser) != 0
        }
        guard browserEnabled else {
            return openExternalUrlString(urlString)
        }

        guard !ownerAppId.isEmpty, owner_session_id > 0 else { return false }

        #if os(macOS)
        if openTarget == .selfTarget {
            if ownerAppId == getBuiltinBrowserAppId().toString() {
                let scheme = URL(string: urlString)?.scheme?.lowercased()
                if let scheme, scheme != "http", scheme != "https" {
                    return openExternalUrlString(urlString)
                }
                if executeOnMain({ macOSLxApp.consumeSelfTargetNavigationInActiveBrowserTab(urlString: urlString) }) {
                    return true
                }
                return false
            }
        }
        #endif

        let openedTab = openTarget == .asideBrowser
            ? openAsideBrowserTab(ownerAppId, owner_session_id, urlString)
            : openBrowserTab(ownerAppId, owner_session_id, urlString)
        guard let openedTab else {
            return false
        }
        let tabId = openedTab.toString()
        guard !tabId.isEmpty else { return false }
        OpenedUrlTabSlot.store(tabId)

        #if os(macOS)
        return executeOnMain { macOSLxApp.presentInternalBrowserTab(tabId: tabId) }
        #elseif os(iOS)
        #if !LINGXIA_NO_WEBVIEW
        return executeOnMain { LxAppBrowser.show(tabId: tabId) }
        #else
        return false
        #endif
        #else
        return false
        #endif
    }

    /// `lx.openExternal`: answers `callbackId` once the system has taken `url`, or with
    /// business code 1006 when no app on this device opens it.
    nonisolated static func openExternal(
        owner_appid: RustStr,
        owner_session_id: UInt64,
        url: RustStr,
        callback_id callbackId: UInt64
    ) -> Bool {
        let ownerAppId = owner_appid.toString()
        let urlString = url.toString()
        let noApp = "1006"
        if let handler = LxApp.openUrlHandler {
            switch executeOnMain({ handler(ownerAppId, owner_session_id, urlString, .external) }) {
            case .handled(let accepted):
                _ = onCallback(callbackId, accepted, accepted ? "" : noApp)
                return true
            case .useDefault:
                break
            }
        }
        guard let target = URL(string: urlString) else {
            _ = onCallback(callbackId, false, noApp)
            return true
        }
        #if os(iOS)
        DispatchQueue.main.async {
            UIApplication.shared.open(target, options: [:]) { opened in
                _ = onCallback(callbackId, opened, opened ? "" : noApp)
            }
        }
        #elseif os(macOS)
        DispatchQueue.main.async {
            let opened = NSWorkspace.shared.open(target)
            _ = onCallback(callbackId, opened, opened ? "" : noApp)
        }
        #else
        _ = onCallback(callbackId, false, "6000")
        #endif
        return true
    }

    nonisolated static func takeOpenedUrlTabId() -> String {
        OpenedUrlTabSlot.take()
    }

    nonisolated static func closeBrowserTab(tab_id: RustStr) -> Bool {
        let tabId = tab_id.toString()
        guard !tabId.isEmpty else { return false }
        #if os(iOS)
        #if !LINGXIA_NO_WEBVIEW
        return executeOnMain { LxAppBrowser.closeTab(tabId: tabId) }
        #else
        return false
        #endif
        #else
        return executeOnMain { browserTabClose(tabId) }
        #endif
    }

    nonisolated static func activateBrowserTab(tab_id: RustStr) -> Bool {
        let tabId = tab_id.toString()
        guard !tabId.isEmpty else { return false }
        #if os(macOS)
        return executeOnMain { macOSLxApp.presentInternalBrowserTab(tabId: tabId) }
        #elseif os(iOS)
        #if !LINGXIA_NO_WEBVIEW
        return executeOnMain { LxAppBrowser.show(tabId: tabId) }
        #else
        return false
        #endif
        #else
        return false
        #endif
    }


    nonisolated static func presentInternalBrowserTab(tab_id: RustStr) -> Bool {
        let tabId = tab_id.toString()
        #if os(macOS)
        return executeOnMain { macOSLxApp.presentInternalBrowserTab(tabId: tabId) }
        #elseif os(iOS)
        // A runtime-opened tab (e.g. a link that opens a new tab) must switch to
        // and display the new tab, same as a directly opened one.
        #if !LINGXIA_NO_WEBVIEW
        return executeOnMain { LxAppBrowser.show(tabId: tabId) }
        #else
        return false
        #endif
        #else
        _ = tabId
        return false
        #endif
    }

    nonisolated static func prepareInternalBrowserTabForInput(tab_id: RustStr) -> Bool {
        let tabId = tab_id.toString()
        #if os(macOS)
        return executeOnMain { macOSLxApp.prepareInternalBrowserTabForInput(tabId: tabId) }
        #else
        _ = tabId
        return false
        #endif
    }

    nonisolated static func terminalOutputReady(session: UInt64) {
        #if os(macOS)
        LingXiaTerminalOutputSignals.shared.raise(session)
        #endif
    }

    nonisolated static func browserSitePinsChanged() {
        #if os(macOS)
        DispatchQueue.main.async {
            macOSLxApp.browserSitePinsChanged()
        }
        #endif
    }

    nonisolated static func browserAddressBarActionsChanged() {
        #if os(macOS)
        DispatchQueue.main.async {
            macOSLxApp.browserAddressBarActionsChanged()
        }
        #endif
    }

    nonisolated static func browserTabsChanged() {
        #if os(macOS)
        DispatchQueue.main.async {
            macOSLxApp.browserTabsChanged()
        }
        #elseif os(iOS) && !LINGXIA_NO_WEBVIEW
        DispatchQueue.main.async {
            LxAppBrowser.tabsChanged()
        }
        #endif
    }

    nonisolated static func share(
        title: RustStr,
        text: RustStr,
        url: RustStr,
        files_json filesJson: RustStr,
        callback_id callbackId: UInt64
    ) -> Bool {
        let titleString = title.toString()
        let textString = text.toString()
        let urlString = url.toString()
        let filesJsonString = filesJson.toString()
        return executeOnMain {
            LxAppShare.share(
                title: titleString,
                text: textString,
                url: urlString,
                filesJson: filesJsonString,
                callbackId: callbackId
            )
        }
    }

    nonisolated static func clipboardWrite(kind: RustStr, payload: RustStr) -> String {
        let kindString = kind.toString()
        let payloadString = payload.toString()
        return executeOnMain {
            LxAppClipboard.write(kind: kindString, payload: payloadString)
        }
    }

    nonisolated static func clipboardRead(kind: RustStr, image_output_path imageOutputPath: RustStr) -> String {
        let kindString = kind.toString()
        let dest = imageOutputPath.toString()
        return executeOnMain {
            LxAppClipboard.read(kind: kindString, imageOutputPath: dest)
        }
    }

    nonisolated static func clipboardClear() -> String {
        executeOnMain {
            LxAppClipboard.clear()
        }
    }

    nonisolated static func clipboardTypes() -> String {
        executeOnMain {
            LxAppClipboard.types()
        }
    }

    public static func handleAppLink(url: URL) {
        guard url.scheme == "https" else { return }
        #if os(iOS)
        MainActor.assumeIsolated { LaunchLink.receive(url) }
        #else
        deliverAppLink(url, deliver: { onApplinkReceived($0) }) {
            LxAppActiveHost.activeShell?.comeForward()
        }
        #endif
    }

    #if os(macOS)
    /// The target can still refuse the open and show only a dialog.
    static func deliverAppLink(_ url: URL, deliver: (String) -> Int32, bringForward: () -> Void) {
        guard deliver(url.absoluteString) > 0 else { return }
        LxAppShell.actOutside.mark()
        bringForward()
    }
    #endif

    nonisolated static func isPushEnabled() -> Bool {
        #if os(iOS)
        return iOSPushManager.isPushEnabledSync()
        #else
        return false
        #endif
    }

    nonisolated static func reviewDocument(file_path filePath: RustStr, mime_type mimeType: RustStr, show_menu showMenu: Bool) -> Bool {
        let pathString = filePath.toString()
        let mimeString = mimeType.toString()
        return executeOnMain {
            LxAppFile.reviewDocument(
                path: pathString,
                mimeType: mimeString.isEmpty ? nil : mimeString,
                showMenu: showMenu
            )
        }
    }

    nonisolated static func openDocumentExternal(file_path filePath: RustStr, mime_type mimeType: RustStr, show_menu showMenu: Bool) -> Bool {
        let pathString = filePath.toString()
        let mimeString = mimeType.toString()
        return executeOnMain {
            LxAppFile.openExternal(
                path: pathString,
                mimeType: mimeString.isEmpty ? nil : mimeString,
                showMenu: showMenu
            )
        }
    }

    nonisolated static func openDocument(file_path filePath: RustStr, mime_type mimeType: RustStr, show_menu showMenu: Bool) -> Bool {
        if reviewDocument(file_path: filePath, mime_type: mimeType, show_menu: showMenu) {
            return true
        }
        return openDocumentExternal(file_path: filePath, mime_type: mimeType, show_menu: showMenu)
    }

    nonisolated static func chooseFile(
        title: RustStr,
        start_in startIn: RustStr,
        multiple: Bool,
        filters_json filtersJson: RustStr,
        callback_id callbackId: UInt64
    ) -> Bool {
        let titleString = title.toString()
        let startInString = startIn.toString()
        let filtersJsonString = filtersJson.toString()
        return executeOnMain {
            LxAppFile.chooseFile(
                title: titleString,
                startIn: startInString,
                multiple: multiple,
                filtersJson: filtersJsonString,
                callbackId: callbackId
            )
        }
    }

    nonisolated static func chooseDirectory(
        title: RustStr,
        start_in startIn: RustStr,
        callback_id callbackId: UInt64
    ) -> Bool {
        let titleString = title.toString()
        let startInString = startIn.toString()
        return executeOnMain {
            LxAppFile.chooseDirectory(
                title: titleString,
                startIn: startInString,
                callbackId: callbackId
            )
        }
    }

    nonisolated static func fileHandleCall(
        callback_id callbackId: UInt64,
        op: RustStr,
        args_json argsJson: RustStr
    ) -> Bool {
        let opString = op.toString()
        let argsString = argsJson.toString()
        return executeOnMain {
            LxAppFile.fileHandleCall(
                callbackId: callbackId,
                op: opString,
                argsJson: argsString
            )
        }
    }

    nonisolated static func revealInFileManager(path: RustStr) -> Bool {
        let pathString = path.toString()
        #if os(macOS)
        return executeOnMain {
            var isDirectory: ObjCBool = false
            guard FileManager.default.fileExists(atPath: pathString, isDirectory: &isDirectory) else {
                return false
            }
            let url = URL(fileURLWithPath: pathString)
            if isDirectory.boolValue {
                return NSWorkspace.shared.open(url)
            }
            NSWorkspace.shared.activateFileViewerSelecting([url])
            return true
        }
        #else
        let _ = pathString
        return false
        #endif
    }
}

#if os(iOS)
typealias LxAppPlatform = iOSLxApp
#elseif os(macOS)
typealias LxAppPlatform = macOSLxApp
#endif
