import Foundation
#if os(macOS)
import AppKit
import CLingXiaRustAPI

/// Where a GPU page sits in a host: the macOS lxapp controller and the Runner share this, so
/// both mount, refresh and show a page the same way.
@MainActor
enum GpuPageMount {
    /// The page's GPU view, or nil when it renders in a WebView.
    static func view(appId: String, sessionId: UInt64, pageInstanceId: String?) -> GpuPageView? {
        let token = GpuPages.token(appId: appId, sessionId: sessionId, pageInstanceId: pageInstanceId)
        return token == 0 ? nil : GpuPages.view(for: token)
    }

    /// Pin `view` in `container` as a WebView page sits; a declared pull to refresh moves it.
    static func attach(_ view: GpuPageView, to container: NSView, below: NSView? = nil) {
        view.translatesAutoresizingMaskIntoConstraints = false
        // A simulated device belongs to the host that mounted the page last; this one sets its own.
        view.simulation = nil
        if let below {
            container.addSubview(view, positioned: .below, relativeTo: below)
        } else {
            container.addSubview(view)
        }
        let pullToRefresh = MacPullToRefreshController.attachIfNeeded(to: view, in: container)
        NSLayoutConstraint.activate(pullToRefresh.pageConstraints(in: container))
        pullToRefresh.didAttachPage()
    }

    /// Pin `view` in `container` over the GPU pages already there, which stay on screen until
    /// the core reveals it: its first frame, or on a first visit its first frame that is not a
    /// busy skeleton (briefly). Without it a new page opens on its bare canvas, then its
    /// skeleton, then its content. `retired` runs once they are gone.
    static func attach(
        _ view: GpuPageView, to container: NSView, over: Bool,
        retired: @escaping @MainActor () -> Void = {}
    ) {
        let outgoing = container.subviews.compactMap { $0 as? GpuPageView }.filter { $0 !== view }
        guard over, let top = outgoing.last else {
            if view.superview !== container { attach(view, to: container) }
            outgoing.forEach(detach)
            return
        }
        // Beneath the page on screen, which covers it until the reveal retires it.
        if view.superview !== container {
            attach(view, to: container, below: outgoing.first)
        } else if container.subviews.firstIndex(of: view)! > container.subviews.firstIndex(of: top)! {
            // Already on top (a page that never left): nothing covers it to wait under.
            outgoing.forEach(detach)
            return
        }
        view.reveal { [weak view, weak container] in
            // Taken away meanwhile: the next page retires these instead.
            guard let view, let container, view.superview === container else { return }
            for page in outgoing where page.superview === container { detach(page) }
            retired()
        }
    }

    static func detach(_ view: NSView?) {
        (view as? GpuPageView)?.cancelReveal()
        view?.lxPullToRefreshController?.unmount()
        view?.removeFromSuperview()
    }

    /// Every GPU page in `container`, the one shown and any still waiting to be replaced.
    static func detachAll(in container: NSView) {
        container.subviews.compactMap { $0 as? GpuPageView }.forEach(detach)
    }

    /// As attaching a page's WebView does: the page's onShow, then onReady after its frame.
    static func shown(appId: String, path: String) {
        lingxia.onPageShow(appId, path)
    }
}
#endif
