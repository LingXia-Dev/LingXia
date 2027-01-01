#if os(macOS)
import AppKit
import WebKit
import XCTest
@testable import lingxia

@MainActor
final class PanelHostViewTests: XCTestCase {
    private func session(_ page: IndependentPanelPage) -> LxAppSession {
        LxAppSession(
            id: LxAppSessionID(rawValue: page.sessionId), appId: "host", path: page.instanceId,
            presentation: .panel, userInfo: ["pageInstanceId": .string(page.instanceId)]
        )
    }

    func testClickDuringSlowSetupStillWaitsForAFrame() async throws {
        let host = LxAppHostView(controller: LxAppController())
        let page = IndependentPanelPage(sessionId: 17, instanceId: "tray")
        let token: Int64 = -172
        let view = GpuPages.view(for: token)
        defer {
            host.unmount()
            GpuPages.dispose(token: token)
        }
        var ready = false
        var intent = PanelIntent()
        host.resolvePage = { _, _, _ in
            PageBindingResult(page_instance_id: RustString("tray"), path: RustString("tray"),
                              webview_ptr: 0, gpu_token: ready ? token : 0)
        }
        host.awaitPanelView = { _, _, _, done in
            Task { @MainActor in
                intent.request()
                try await Task.sleep(nanoseconds: 350_000_000)
                ready = true
                done(true)
            }
        }
        var watched = false
        view.watchFrame = { watch in
            if watch { watched = true }
            return true
        }
        try await host.preparePanel(page, session: session(page), show: intent.requested)
        XCTAssertTrue(host.isMounted(page))
        XCTAssertTrue(watched)
    }

    func testNavigationKeepsTheOldPageUntilCommitAndAnimatesTheSwap() async throws {
        let container = NSView(frame: NSRect(x: 0, y: 0, width: 300, height: 400))
        container.wantsLayer = true
        let content = PanelContent(container: container, controller: LxAppController())
        let first = IndependentPanelPage(sessionId: 17, instanceId: "tray")
        let second = IndependentPanelPage(sessionId: 17, instanceId: "detail")
        let old = content.host
        defer {
            content.host.unmount()
            GpuPages.dispose(token: -173)
            GpuPages.dispose(token: -174)
        }
        func prepare(_ host: LxAppHostView, _ page: IndependentPanelPage, _ token: Int64) async throws {
            GpuPages.view(for: token).watchFrame = { _ in true }
            host.resolvePage = { _, _, _ in
                PageBindingResult(page_instance_id: RustString(page.instanceId), path: RustString(page.instanceId),
                                  webview_ptr: 0, gpu_token: token)
            }
            try await host.preparePanel(page, session: session(page), show: true)
        }
        try await prepare(old, first, -173)
        let next = content.stage(second)
        XCTAssertTrue(container.subviews.last === old)
        try await prepare(next, second, -174)
        XCTAssertTrue(old.isMounted(first))
        content.commit(next, animation: .push)
        XCTAssertNil(old.superview)
        XCTAssertTrue(content.host.isMounted(second))
        XCTAssertNotNil(container.layer?.animation(forKey: kCATransition))
    }

    func testSetupTimeoutHasARecoveryAction() async throws {
        let container = NSView(frame: NSRect(x: 0, y: 0, width: 300, height: 400))
        let content = PanelContent(container: container, controller: LxAppController())
        let page = IndependentPanelPage(sessionId: 17, instanceId: "tray")
        content.host.resolvePage = { _, _, _ in
            PageBindingResult(page_instance_id: RustString("tray"), path: RustString("tray"),
                              webview_ptr: 0, gpu_token: 0)
        }
        content.host.awaitPanelView = { _, _, _, _ in }
        var retried = false
        do {
            try await content.host.preparePanel(page, session: session(page), show: true, setupLimitNs: 0)
            XCTFail("Missing view")
        } catch is LxAppErrorPayload {
            content.showFailure { retried = true }
        }
        XCTAssertTrue(content.failed)
        let stack = try XCTUnwrap(container.subviews.last?.subviews.first as? NSStackView)
        let buttons = try XCTUnwrap(stack.arrangedSubviews.last as? NSStackView)
        let retry = try XCTUnwrap(buttons.arrangedSubviews.last as? NSButton)
        retry.performClick(nil)
        XCTAssertTrue(retried)
        content.commit(content.host, animation: .none)
        XCTAssertFalse(content.failed)
    }

    func testLateViewReplacesRecoveryWithoutRetry() async throws {
        let container = NSView(frame: NSRect(x: 0, y: 0, width: 300, height: 400))
        let content = PanelContent(container: container, controller: LxAppController())
        let page = IndependentPanelPage(sessionId: 17, instanceId: "late")
        let token: Int64 = -176
        defer {
            content.host.unmount()
            GpuPages.dispose(token: token)
        }
        var ready = false
        var deliver: (@MainActor (Bool) -> Void)?
        content.host.resolvePage = { _, _, _ in
            PageBindingResult(page_instance_id: RustString("late"), path: RustString("late"),
                              webview_ptr: 0, gpu_token: ready ? token : 0)
        }
        content.host.awaitPanelView = { _, _, _, done in deliver = done }
        GpuPages.view(for: token).watchFrame = { _ in true }
        try await content.host.preparePanel(page, session: session(page), show: true, setupLimitNs: 0) {
            content.showFailure { XCTFail("Retry was not needed") }
            ready = true
            deliver?(true)
        }
        XCTAssertTrue(content.failed)
        content.commit(content.host, animation: .none)
        XCTAssertTrue(content.host.isMounted(page))
        XCTAssertFalse(content.failed)
    }

    func testFailedDocumentReleasesTheFloatBeforeOrAfterItStartsWaiting() {
        for early in [true, false] {
            let host = LxAppHostView(controller: LxAppController())
            let view = WKWebView(frame: .zero)
            host.attach(view, reportsPageShow: false)
            defer { host.unmount() }
            func fail() {
                view.navigationDelegate?.webView?(
                    view, didFailProvisionalNavigation: nil, withError: URLError(.cannotConnectToHost)
                )
            }
            var calls = 0
            if early { fail() }
            host.whenPageDraws { calls += 1 }
            fail()
            XCTAssertEqual(calls, 1)
        }
    }

    func testParkedCurrentFrameCoversWithThePageCanvas() {
        let view = GpuPages.view(for: -175)
        defer { GpuPages.dispose(token: -175) }
        let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 300, height: 400),
                            styleMask: .borderless, backing: .buffered, defer: false)
        panel.contentView?.addSubview(view)
        view.frame = panel.contentView!.bounds
        view.chrome = GpuHostChrome(canvas: .purple, bar: .black, barLine: .black,
                                    content: .white, contentMuted: .gray, accent: .blue, dark: true)
        view.watchFrame = { _ in true }
        view.parkPanel()
        view.panelFrameCompleted()
        XCTAssertTrue(view.panelFrameReady(wake: {}))
        XCTAssertEqual(view.metalView.layer?.sublayers?.last?.backgroundColor, NSColor.purple.cgColor)
        view.stopWatchingPanel()
    }

    func testParkedCpuFrameReturnsAtOnceAndALostOneOpensOnTheCanvas() {
        let view = GpuPages.view(for: -176)
        defer { GpuPages.dispose(token: -176) }
        let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 300, height: 400),
                            styleMask: .borderless, backing: .buffered, defer: false)
        panel.contentView?.addSubview(view)
        view.frame = panel.contentView!.bounds
        view.watchFrame = { _ in true }
        let side = 4
        let pixels = [UInt8](repeating: 255, count: side * side * 4)
        XCTAssertTrue(pixels.withUnsafeBytes {
            view.show(pixels: $0.baseAddress!, length: $0.count, area: .init(x1: side, y1: side),
                      width: side, height: side)
        })
        let layers = view.metalView.layer?.sublayers?.count ?? 0
        view.parkPanel()
        XCTAssertTrue(view.panelFrameReady(wake: {}))
        XCTAssertEqual(view.metalView.layer?.sublayers?.count ?? 0, layers)
        XCTAssertNotNil(view.metalView.layer?.contents)
        view.parkPanel()
        view.trimHiddenOverlay()
        for _ in 0..<2 {
            XCTAssertTrue(view.panelFrameReady(wake: {}), "a held frame is enough to open")
            XCTAssertEqual(view.metalView.layer?.sublayers?.count ?? 0, layers + 1)
        }
        view.stopWatchingPanel()
    }

    func testViewWithNoWebViewHoldsItsFirstFrameAndKeepsItsMount() async throws {
        let page = IndependentPanelPage(sessionId: 17, instanceId: "tray")
        let session = LxAppSession(
            id: LxAppSessionID(rawValue: page.sessionId), appId: "host", path: "tray",
            presentation: .panel, userInfo: ["pageInstanceId": .string(page.instanceId)]
        )
        let host = LxAppHostView(controller: LxAppController())
        let token: Int64 = -171
        let view = GpuPages.view(for: token)
        defer {
            host.unmount()
            GpuPages.dispose(token: token)
        }
        var liveToken = token
        host.resolvePage = { _, _, _ in
            PageBindingResult(page_instance_id: RustString("tray"), path: RustString("tray"),
                              webview_ptr: 0, gpu_token: liveToken)
        }
        var current = false
        var waits = 0
        view.watchFrame = { watch in
            if watch && !current {
                waits += 1
                Task { @MainActor in
                    current = true
                    GpuPages.frameCompleted(token: token)
                }
            }
            return current
        }
        try await host.preparePanel(page, session: session, show: true)
        XCTAssertTrue(current)
        XCTAssertNil(host.webView)
        XCTAssertTrue(host.isMounted(page))
        XCTAssertEqual(waits, 1)

        host.parkPanel()
        let constraints = host.constraints
        try await host.preparePanel(page, session: session, show: true)
        XCTAssertEqual(waits, 1)
        XCTAssertEqual(host.constraints, constraints, "a return must not attach the view again")

        host.parkPanel()
        current = false
        try await host.preparePanel(page, session: session, show: true)
        XCTAssertEqual(waits, 2, "the renderer rejected the retained size or theme")
        liveToken -= 1
        XCTAssertFalse(host.isMounted(page), "the renderer was replaced")
        liveToken = token
        view.removeFromSuperview()
        XCTAssertFalse(host.isMounted(page), "another window took the view")
    }
}
#endif
