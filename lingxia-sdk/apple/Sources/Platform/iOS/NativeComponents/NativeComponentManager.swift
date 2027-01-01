#if !LINGXIA_NO_WEBVIEW
import Foundation
import WebKit
import OSLog
import CLingXiaRustAPI

private let nativeComponentLog = OSLog(subsystem: "LingXia", category: "NativeComponent")

#if os(iOS)
import UIKit

// MARK: - Protocols

@MainActor
protocol LxNativeComponent: AnyObject {
    var id: String { get }
    var view: UIView { get }

    func mount(in host: UIView)
    func update(props: [String: Any])
    func setFrame(_ frame: CGRect)
    func focus()
    func blur()
    func handleCommand(name: String, params: [String: Any]?)
    func unmount()
}

@MainActor
protocol LxNativeComponentFactory {
    func make(
        id: String,
        initialProps: [String: Any],
        eventSink: @escaping (_ event: [String: Any]) -> Void
    ) -> LxNativeComponent
}

// MARK: - Component Manager

@MainActor
final class NativeComponentManager {
    private weak var scrollView: UIScrollView?
    private weak var hostView: UIView?

    private var components: [String: LxNativeComponent] = [:]
    private var componentPage: [String: String] = [:]
    private var componentAdjustPosition: [String: Bool] = [:]
    private var readyComponentIds: Set<String> = []
    private var pendingEventsByComponent: [String: [[String: Any]]] = [:]
    private var pageComponents: [String: Set<String>] = [:]
    // Monotonic generation per component id. Used to drop stale async events from old instances.
    private var componentEpochs: [String: UInt64] = [:]
    private var lastAppliedViewportRect: [String: CGRect] = [:]
    private let frameEpsilon: CGFloat = 0.5
    private let defaultPageId: String
    private let appId: String
    private var factories: [String: LxNativeComponentFactory] = [:]
    private let eventSink: (_ payload: [String: Any]) -> Void

    private var webOverlayCoverageRestore: [String: Bool] = [:]
    private var scrollBounceRestore: (bounces: Bool, alwaysBounceVertical: Bool)? = nil
    private let inactivePageStopDelayNs: UInt64 = 60_000_000_000
    private let maxPendingNativeEventsPerComponent: Int = 8
    private var pageInactiveStopTasks: [String: Task<Void, Never>] = [:]
    private var pageInactiveStopGeneration: [String: UInt64] = [:]
    private var componentPlaybackIntent: [String: Bool] = [:]
    private var componentsPendingAutoResume: Set<String> = []
    private var inactivePages: Set<String> = []

    init(
        scrollView: UIScrollView,
        hostView: UIView,
        appId: String,
        defaultPageId: String,
        eventSink: @escaping (_ payload: [String: Any]) -> Void
    ) {
        self.scrollView = scrollView
        self.hostView = hostView
        self.appId = appId
        self.defaultPageId = defaultPageId
        self.eventSink = eventSink
    }

    func register(type: String, factory: LxNativeComponentFactory) {
        factories[type] = factory
    }

    func handle(message: [String: Any]) {
        guard let action = message["action"] as? String else { return }

        switch action {
        case "component.mount":
            handleMount(message)
        case "component.update":
            handleUpdate(message)
        case "component.unmount":
            handleUnmount(message)
        case "component.ready":
            handleReady(message)
        case "component.focus":
            handleFocus(message)
        case "component.blur":
            handleBlur(message)
        case "component.command":
            handleCommand(message)
        case "component.coverage":
            handleCoverage(message)
        case "page.lifecycle":
            handlePageLifecycle(message)
        default:
            break
        }
    }

    private func handleReady(_ parameters: [String: Any]) {
        guard let id = parameters["id"] as? String, !id.isEmpty else { return }
        readyComponentIds.insert(id)
        guard let pending = pendingEventsByComponent.removeValue(forKey: id) else { return }
        for payload in pending {
            eventSink(payload)
        }
    }

    private func handleMount(_ parameters: [String: Any]) {
        guard let id = parameters["id"] as? String,
              let type = parameters["type"] as? String,
              let rectDict = parameters["rect"] as? [String: Any] else {
            return
        }

        let pageId = resolvePageId(parameters)
        let props = (parameters["props"] as? [String: Any]) ?? [:]
        let zIndex = CGFloat(parameters["zIndex"] as? Double ?? 0)
        let cornerRadius = CGFloat(parameters["cornerRadius"] as? Double ?? 0)

        let rect = rectFrom(dict: rectDict)

        guard components[id] == nil, let factory = factories[type] else {
            LXLog.error("NativeComponentManager mount skipped for id=\(id) type=\(type)", category: "NativeComponent")
            return
        }

        let nextEpoch = (componentEpochs[id] ?? 0) + 1
        componentEpochs[id] = nextEpoch
        let component = factory.make(id: id, initialProps: props) { [weak self] event in
            guard let self else { return }
            // Guard against stale events from a previously unmounted instance that shared the same id.
            guard self.componentEpochs[id] == nextEpoch else { return }
            guard self.components[id] != nil else { return }
            self.dispatchComponentEvent(componentId: id, event: event)
        }
        components[id] = component
        componentPage[id] = pageId
        componentAdjustPosition[id] = parseAdjustPosition(props)
        pageComponents[pageId, default: []].insert(id)

        guard let host = hostView else {
            LXLog.error("Failed to mount component \(id) (no container)", category: "NativeComponent")
            return
        }
        component.mount(in: host)
        // Register for touch routing: WebKit may add WKChildScrollViews on top of our overlay
        // host at any time. LingXiaTouchRoutingWebView routes overlay hits in content space.
        if let sv = scrollView {
            NativeComponentHitRouter.shared.registerNativeView(component.view, in: sv)
        }
        os_log("NativeComponent %{public}@ mounted in overlay", log: nativeComponentLog, type: .info, id)

        // JS measureElement sends document coordinates, which are the overlay host's content coordinates.
        let alignedTargetRect = stablePixelAligned(rect)
        component.setFrame(alignedTargetRect)
        lastAppliedViewportRect[id] = alignedTargetRect
        component.update(props: props)
        component.view.layer.cornerRadius = cornerRadius
        if #available(iOS 13.0, *) {
            component.view.layer.cornerCurve = .continuous
        }
        component.view.layer.masksToBounds = true
        component.view.layer.zPosition = zIndex

        if cornerRadius > 0 {
            component.update(props: ["cornerRadius": cornerRadius])
        }
    }

    private func handleUpdate(_ parameters: [String: Any]) {
        guard let id = parameters["id"] as? String,
              let component = components[id] else { return }

        if let rectDict = parameters["rect"] as? [String: Any] {
            applyViewportFrame(componentId: id, component: component, rect: rectFrom(dict: rectDict))
        }
        if let props = parameters["props"] as? [String: Any] {
            if props["adjustPosition"] != nil || props["adjust-position"] != nil {
                componentAdjustPosition[id] = parseAdjustPosition(props)
            }
            component.update(props: props)
        }
        if let zIndex = parameters["zIndex"] as? Double {
            component.view.layer.zPosition = CGFloat(zIndex)
        }
        if let radius = parameters["cornerRadius"] as? Double {
            component.view.layer.cornerRadius = CGFloat(radius)
            component.view.layer.masksToBounds = true
            component.update(props: ["cornerRadius": radius])
        }
    }

    private func handleUnmount(_ parameters: [String: Any]) {
        guard let id = parameters["id"] as? String,
              !id.isEmpty else { return }
        let pageId = resolvePageId(parameters)
        unmountComponent(id: id, pageId: pageId)
    }

    private func handleFocus(_ parameters: [String: Any]) {
        guard let id = parameters["id"] as? String,
              let component = components[id] else { return }
        component.focus()
        if shouldEnsureVisibleForEvent(componentId: id, eventName: "focus") {
            ensureVisible(component.view.frame, in: component.view.superview)
        }
    }

    private func handleBlur(_ parameters: [String: Any]) {
        guard let id = parameters["id"] as? String,
              let component = components[id] else { return }
        component.blur()
    }

    private func handleCommand(_ parameters: [String: Any]) {
        guard let id = parameters["id"] as? String,
              let name = parameters["name"] as? String,
              let component = components[id] else { return }
        switch name {
        case "play":
            componentPlaybackIntent[id] = true
        case "pause", "stop":
            componentPlaybackIntent[id] = false
            componentsPendingAutoResume.remove(id)
        default:
            break
        }
        let params = parameters["params"] as? [String: Any]
        component.handleCommand(name: name, params: params)
    }

    private func handlePageLifecycle(_ parameters: [String: Any]) {
        let pageId = resolvePageId(parameters)
        guard let state = parameters["state"] as? String else { return }
        switch state {
        case "inactive":
            if inactivePages.insert(pageId).inserted {
                pausePage(pageId)
            }
        case "active":
            inactivePages.remove(pageId)
            resumePage(pageId)
        case "destroyed":
            inactivePages.remove(pageId)
            unmountPage(pageId)
        default:
            break
        }
    }

    func teardownAll() {
        cancelAllInactivePageStops()
        inactivePages.removeAll()
        componentsPendingAutoResume.removeAll()
        componentPlaybackIntent.removeAll()
        let allIds = Array(components.keys)
        allIds.forEach { id in
            unmountComponent(id: id, pageId: componentPage[id])
        }
        pageComponents.removeAll()
    }

    // MARK: - Helpers

    private func dispatchComponentEvent(componentId: String, event: [String: Any]) {
        guard let component = components[componentId] else { return }
        var payload = event
        if let eventName = payload["event"] as? String,
           shouldEnsureVisibleForEvent(componentId: componentId, eventName: eventName) {
            ensureVisible(component.view.frame, in: component.view.superview)
        }
        updatePlaybackIntent(componentId: componentId, event: payload["event"] as? String)
        payload["action"] = "component.event"
        payload["id"] = componentId
        payload["componentId"] = componentId
        if let pageId = componentPage[componentId] {
            payload["pageId"] = pageId
        }
        emitEventToView(componentId: componentId, payload: payload)
    }

    private func emitEventToView(componentId: String, payload: [String: Any]) {
        if readyComponentIds.contains(componentId) {
            eventSink(payload)
            return
        }
        var queue = pendingEventsByComponent[componentId] ?? []
        queue.append(payload)
        if queue.count > maxPendingNativeEventsPerComponent {
            queue.removeFirst(queue.count - maxPendingNativeEventsPerComponent)
        }
        pendingEventsByComponent[componentId] = queue
    }

    private func resolvePageId(_ dict: [String: Any]) -> String {
        if let pageId = dict["pageId"] as? String, !pageId.isEmpty {
            return pageId
        }
        return defaultPageId
    }

    private func parseAdjustPosition(_ props: [String: Any]) -> Bool {
        if let raw = props["adjustPosition"] {
            return readBooleanProp(raw, default: true)
        }
        if let raw = props["adjust-position"] {
            return readBooleanProp(raw, default: true)
        }
        return true
    }

    private func readBooleanProp(_ raw: Any, default defaultValue: Bool) -> Bool {
        if let boolValue = raw as? Bool { return boolValue }
        if let number = raw as? NSNumber { return number.boolValue }
        if let string = raw as? String {
            let normalized = string.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            if normalized == "true" || normalized == "1" { return true }
            if normalized == "false" || normalized == "0" { return false }
        }
        return defaultValue
    }

    private func rectFrom(dict: [String: Any]) -> CGRect {
        let x = CGFloat((dict["x"] as? Double) ?? 0)
        let y = CGFloat((dict["y"] as? Double) ?? 0)
        let w = CGFloat((dict["width"] as? Double) ?? 0)
        let h = CGFloat((dict["height"] as? Double) ?? 0)
        return CGRect(x: x, y: y, width: w, height: h)
    }

    private func ensureVisible(_ rect: CGRect, in container: UIView?) {
        guard let scrollView = scrollView, let container = container else { return }
        let rectInScrollView = scrollView.convert(rect, from: container)
        let adjustedInset = scrollView.adjustedContentInset
        let topSafe: CGFloat = 12
        let currentOffsetY = scrollView.contentOffset.y
        let visibleTop = currentOffsetY + adjustedInset.top + topSafe
        let visibleBottom = currentOffsetY + scrollView.bounds.height - adjustedInset.bottom

        var targetOffsetY = currentOffsetY
        if rectInScrollView.maxY > visibleBottom {
            targetOffsetY += rectInScrollView.maxY - visibleBottom
        } else if rectInScrollView.minY < visibleTop {
            targetOffsetY += rectInScrollView.minY - visibleTop
        } else {
            return
        }

        let minOffsetY = -adjustedInset.top
        let maxOffsetY = max(minOffsetY, scrollView.contentSize.height - scrollView.bounds.height + adjustedInset.bottom)
        let clampedOffsetY = min(max(targetOffsetY, minOffsetY), maxOffsetY)
        guard abs(clampedOffsetY - currentOffsetY) > 0.5 else { return }
        scrollView.setContentOffset(
            CGPoint(x: scrollView.contentOffset.x, y: clampedOffsetY),
            animated: true
        )
    }


    private func shouldEnsureVisibleForEvent(componentId: String, eventName: String) -> Bool {
        eventName == "focus" && componentAdjustPosition[componentId] != false
    }











    private func unmountPage(_ pageId: String) {
        cancelInactivePageStop(pageId)
        guard let ids = pageComponents.removeValue(forKey: pageId) else { return }
        for id in ids {
            unmountComponent(id: id, pageId: pageId)
        }
    }

    private func pausePage(_ pageId: String) {
        guard let ids = pageComponents[pageId] else { return }
        for id in ids {
            guard let component = components[id] else { continue }
            let shouldAutoResume = componentsPendingAutoResume.contains(id) || componentPlaybackIntent[id] == true
            if shouldAutoResume {
                componentsPendingAutoResume.insert(id)
            } else {
                componentsPendingAutoResume.remove(id)
            }
            component.blur()
            component.view.isHidden = true
            component.handleCommand(name: "pause", params: nil)
        }
        scheduleInactivePageStop(pageId)
    }

    private func resumePage(_ pageId: String) {
        cancelInactivePageStop(pageId)
        guard let ids = pageComponents[pageId] else { return }
        for id in ids {
            guard let component = components[id] else { continue }
            component.view.isHidden = false
            if componentsPendingAutoResume.remove(id) != nil {
                component.handleCommand(name: "play", params: nil)
            }
        }
    }

    private func scheduleInactivePageStop(_ pageId: String) {
        cancelInactivePageStop(pageId)
        let delayNs = inactivePageStopDelayNs
        let generation = (pageInactiveStopGeneration[pageId] ?? 0) + 1
        pageInactiveStopGeneration[pageId] = generation
        pageInactiveStopTasks[pageId] = Task { [weak self] in
            do {
                try await Task.sleep(nanoseconds: delayNs)
            } catch {
                return
            }
            guard !Task.isCancelled else { return }
            self?.applyInactivePageStop(pageId, generation: generation)
        }
    }

    private func cancelInactivePageStop(_ pageId: String) {
        pageInactiveStopGeneration[pageId] = (pageInactiveStopGeneration[pageId] ?? 0) + 1
        pageInactiveStopTasks.removeValue(forKey: pageId)?.cancel()
    }

    private func cancelAllInactivePageStops() {
        pageInactiveStopTasks.values.forEach { $0.cancel() }
        pageInactiveStopTasks.removeAll()
    }

    private func applyInactivePageStop(_ pageId: String, generation: UInt64) {
        guard pageInactiveStopGeneration[pageId] == generation else { return }
        pageInactiveStopTasks.removeValue(forKey: pageId)
        guard let ids = pageComponents[pageId] else { return }
        for id in ids {
            components[id]?.handleCommand(name: "stop", params: nil)
        }
    }

    private func unmountComponent(id: String, pageId: String?) {
        componentsPendingAutoResume.remove(id)
        componentPlaybackIntent.removeValue(forKey: id)
        readyComponentIds.remove(id)
        pendingEventsByComponent.removeValue(forKey: id)
        guard let component = components.removeValue(forKey: id) else { return }
        // Stop routing touches before unmount.
        NativeComponentHitRouter.shared.unregisterNativeView(component.view)
        component.unmount()
        lastAppliedViewportRect.removeValue(forKey: id)
        if let pageId {
            var set = pageComponents[pageId] ?? []
            set.remove(id)
            if set.isEmpty {
                pageComponents.removeValue(forKey: pageId)
                inactivePages.remove(pageId)
                cancelInactivePageStop(pageId)
            } else {
                pageComponents[pageId] = set
            }
        }
        componentPage.removeValue(forKey: id)
        componentAdjustPosition.removeValue(forKey: id)
    }

    private func updatePlaybackIntent(componentId: String, event: String?) {
        switch event {
        case "play", "playing":
            componentPlaybackIntent[componentId] = true
        case "pause", "stop", "ended", "error":
            componentPlaybackIntent[componentId] = false
        default:
            break
        }
    }


    private func handleCoverage(_ parameters: [String: Any]) {
        guard let id = parameters["id"] as? String,
              let covered = parameters["covered"] as? Bool else { return }
        setWebOverlayCoverage(componentId: id, covered: covered)
    }

    func setWebOverlayCoverage(componentId: String, covered: Bool) {
        let _ = (componentId, covered)
    }

    private func updateScrollBounceSuppression() {
        guard let scrollView else { return }
        let suppress = !webOverlayCoverageRestore.isEmpty

        if suppress {
            if scrollBounceRestore == nil {
                scrollBounceRestore = (
                    bounces: scrollView.bounces,
                    alwaysBounceVertical: scrollView.alwaysBounceVertical
                )
            }
            scrollView.bounces = false
            scrollView.alwaysBounceVertical = false
            return
        }

        guard let restore = scrollBounceRestore else { return }
        scrollView.bounces = restore.bounces
        scrollView.alwaysBounceVertical = restore.alwaysBounceVertical
        scrollBounceRestore = nil
    }

    // Use edge rounding without extra height fudge to avoid visual jitter during continuous tracking.
    private func stablePixelAligned(_ rect: CGRect) -> CGRect {
        let scale = UIScreen.main.scale
        let xpx = (rect.origin.x * scale).rounded()
        let ypx = (rect.origin.y * scale).rounded()
        let wpx = max(1, (rect.size.width * scale).rounded())
        let hpx = max(1, (rect.size.height * scale).rounded())
        return CGRect(x: xpx / scale, y: ypx / scale, width: wpx / scale, height: hpx / scale)
    }

    private func applyViewportFrame(componentId: String, component: LxNativeComponent, rect: CGRect) {
        // JS measureElement sends document coordinates (viewport + window.scrollY).
        // The overlay host is constrained to contentLayoutGuide, so document coordinates
        // map directly to content coordinates — do NOT add contentOffset again.
        let aligned = stablePixelAligned(rect)
        if let last = lastAppliedViewportRect[componentId],
           rectDistance(last, aligned) <= frameEpsilon {
            return
        }
        component.setFrame(aligned)
        lastAppliedViewportRect[componentId] = aligned
    }

    private func rectDistance(_ lhs: CGRect, _ rhs: CGRect) -> CGFloat {
        let dx = abs(lhs.origin.x - rhs.origin.x)
        let dy = abs(lhs.origin.y - rhs.origin.y)
        let dw = abs(lhs.size.width - rhs.size.width)
        let dh = abs(lhs.size.height - rhs.size.height)
        return max(max(dx, dy), max(dw, dh))
    }
}

/// The WKWebView class LingXia creates on iOS (looked up by name from Rust):
/// native components get their touches before WebKit's content view does.
@objc(LingXiaTouchRoutingWebView)
final class LingXiaTouchRoutingWebView: InputReportingWebView {
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        let webHit = super.hitTest(point, with: event)
        if let nativeView = NativeComponentHitRouter.shared.nativeView(at: point, in: self, webHit: webHit, event: event) {
            return nativeView
        }
        return webHit
    }
}

#endif
#endif
