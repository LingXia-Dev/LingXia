#if os(macOS)
import AppKit

struct IndependentPanelPage: Equatable {
    let sessionId: UInt64
    let instanceId: String

    func isCurrent(sessionId: UInt64, top: String?) -> Bool {
        self.sessionId == sessionId && instanceId == top
    }
}

/// Only a hide or a successful presentation consumes the request. A redirect can
/// retire the page being prepared before its replacement reaches the host.
struct PanelIntent {
    private(set) var requested = false
    private(set) var preparing = false
    mutating func request() { requested = true }
    mutating func hide() { requested = false }
    mutating func shown() { requested = false }
    mutating func beginOpen() -> Bool {
        guard !preparing else { return false }
        preparing = true
        return true
    }
    mutating func opened() { preparing = false }
}

@MainActor
final class PanelContent: NSObject {
    let container: NSView
    private(set) var host: LxAppHostView
    private let transition = LxAppPageTransition()
    private var failure: NSView?
    private var retry: (() -> Void)?

    init(container: NSView, controller: LxAppController) {
        self.container = container
        host = LxAppHostView(controller: controller)
        super.init()
        insert(host)
    }

    private func insert(_ view: NSView) {
        view.frame = container.bounds
        view.autoresizingMask = [.width, .height]
        container.addSubview(view, positioned: .below, relativeTo: nil)
    }

    func stage(_ page: IndependentPanelPage) -> LxAppHostView {
        if host.mountedSession == nil || host.isMounted(page) { return host }
        let next = LxAppHostView(controller: host.controller)
        insert(next)
        return next
    }

    func discard(_ view: LxAppHostView) {
        guard view !== host else { return }
        view.unmount()
        view.removeFromSuperview()
    }

    func commit(_ view: LxAppHostView, animation: LxAppAnimation) {
        failure?.removeFromSuperview()
        failure = nil
        retry = nil
        guard view !== host else { return }
        transition.install(animation, on: container)
        let old = host
        host = view
        discard(old)
    }

    func showFailure(retry: @escaping () -> Void) {
        failure?.removeFromSuperview()
        self.retry = retry
        let panel = GpuPageView.makeRecoveryPanel(
            messageKey: "lx_gpu_recovery_display_failed", actionKey: "lx_gpu_recovery_retry",
            target: self, retry: #selector(tryAgain)
        )
        panel.frame = container.bounds
        panel.autoresizingMask = [.width, .height]
        panel.layer?.backgroundColor = container.layer?.backgroundColor ?? NSColor.windowBackgroundColor.cgColor
        container.addSubview(panel)
        failure = panel
        NSAccessibility.post(element: panel, notification: .layoutChanged)
    }

    var failed: Bool { failure != nil }

    @objc private func tryAgain() { retry?() }
}

/// One deadline for a presentation. A frame wakes the waiter to check the latest
/// measurement again, without restarting the deadline.
@MainActor
final class PanelReadiness {
    static let limitMs: UInt64 = 300
    private let (events, signal) = AsyncStream<Bool>.makeStream()

    func cancel() { signal.finish() }

    func untilReady(
        limitNs: UInt64 = PanelReadiness.limitMs * 1_000_000,
        onTimeout: (@MainActor () -> Void)? = nil,
        _ ready: (_ wake: @escaping @MainActor () -> Void) throws -> Bool
    ) async throws -> Bool {
        let wake = { @MainActor [signal] in _ = signal.yield(true) }
        try Task.checkCancellation()
        if try ready(wake) { return true }
        let deadline = Task { [signal] in
            try await Task.sleep(nanoseconds: limitNs)
            signal.yield(false)
        }
        defer {
            deadline.cancel()
            signal.finish()
        }
        for await frame in events {
            try Task.checkCancellation()
            if !frame {
                guard let onTimeout else { return false }
                onTimeout()
                continue
            }
            if try ready(wake) { return true }
        }
        throw CancellationError()
    }
}
#endif
