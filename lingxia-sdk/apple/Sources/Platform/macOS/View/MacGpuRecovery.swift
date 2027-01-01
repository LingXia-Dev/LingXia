import Foundation
#if os(macOS)
import AppKit
import CLingXiaRustAPI

/// Host-owned recovery chrome; page content cannot replace its action.
extension GpuPageView {
    /// The core's message codes, then its action codes (0 retry, 1 reload, 2 keep waiting).
    private static let messages = ["update_required", "session_failed", "update_failed", "display_failed", "slow_load"]
    private static let actions = ["retry", "reload", "keep_waiting"]
    private static let keepWaiting = 2
    private static let detailId = "lx-recovery-detail"

    /// `detail`, when not empty, is the error itself (a dev build): small, monospaced and
    /// selectable under the message.
    func showRecovery(message: Int32, action: Int32, covers: Bool, back: Bool, detail: String = "") {
        recoveryPanel?.removeFromSuperview()
        recoveryPanel = nil
        recoveryCovers = false
        guard Self.messages.indices.contains(Int(message)) else { return }
        let actionKey = Self.actions.indices.contains(Int(action))
            ? "lx_gpu_recovery_\(Self.actions[Int(action)])" : nil
        let panel = Self.makeRecoveryPanel(
            messageKey: "lx_gpu_recovery_\(Self.messages[Int(message)])", actionKey: actionKey,
            target: self, retry: #selector(recoveryAction(_:)), tag: Int(action),
            back: back ? #selector(recoveryBack(_:)) : nil, detail: detail
        )
        addSubview(panel)
        recoveryPanel = panel
        recoveryCovers = covers
        // Who waits past the core's own limit hears of a failure only here.
        if covers, !revealsBlank { revealed(blank: false) }
        recolorRecovery()
        layoutRecovery()
        NSAccessibility.post(element: panel, notification: .layoutChanged)
    }

    static func makeRecoveryPanel(
        messageKey: String, actionKey: String?, target: AnyObject, retry: Selector,
        tag: Int = 0, back: Selector? = nil, detail: String = ""
    ) -> NSView {
        let panel = NSView()
        panel.wantsLayer = true
        panel.setAccessibilityElement(true)
        panel.setAccessibilityRole(.group)
        panel.setAccessibilityIdentifier("lx-recovery")
        let text = NSTextField(wrappingLabelWithString: "")
        text.followLanguage { [weak panel] field in
            field.stringValue = L10n.string(messageKey)
            panel?.superview?.needsLayout = true
        }
        text.alignment = .center
        text.font = .systemFont(ofSize: 15)
        text.setAccessibilityIdentifier("lx-recovery-message")
        var rows: [NSView] = [text]
        var error: NSTextField?
        if !detail.isEmpty {
            let field = NSTextField(wrappingLabelWithString: detail)
            field.alignment = .center
            field.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
            field.isSelectable = true
            // Truncating as the line break mode would hold it to one line; wrap, and cut only the sixth.
            field.maximumNumberOfLines = 6
            field.lineBreakMode = .byWordWrapping
            field.cell?.truncatesLastVisibleLine = true
            field.setAccessibilityIdentifier(Self.detailId)
            rows.append(field)
            error = field
        }
        let stack = NSStackView(views: rows)
        stack.orientation = .vertical
        stack.spacing = 12
        stack.translatesAutoresizingMaskIntoConstraints = false
        let buttons = NSStackView()
        buttons.orientation = .horizontal
        buttons.spacing = 24
        if let back {
            let button = NSButton(title: "", target: target, action: back)
            button.followLanguage { $0.title = L10n.string("lx_gpu_recovery_back") }
            button.isBordered = false
            button.setAccessibilityIdentifier("lx-recovery-back")
            buttons.addArrangedSubview(button)
        }
        if let actionKey {
            let button = NSButton(title: "", target: target, action: retry)
            button.followLanguage { $0.title = L10n.string(actionKey) }
            button.isBordered = false
            button.setAccessibilityIdentifier("lx-recovery-action")
            button.tag = tag
            buttons.addArrangedSubview(button)
        }
        if !buttons.arrangedSubviews.isEmpty {
            stack.addArrangedSubview(buttons)
        }
        panel.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: panel.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: panel.centerYAnchor),
            stack.widthAnchor.constraint(lessThanOrEqualTo: panel.widthAnchor, constant: -32),
            text.widthAnchor.constraint(lessThanOrEqualToConstant: 360),
        ] + (error.map { [$0.widthAnchor.constraint(lessThanOrEqualToConstant: 480)] } ?? []))
        return panel
    }

    /// Placed by frame: the page's bounds may be a simulated viewport, which constraints to
    /// its edges do not follow. A banner leaves a retained frame visible above it; otherwise
    /// nothing of the page shows.
    func layoutRecovery() {
        guard let panel = recoveryPanel else { return }
        var frame = bounds
        if !recoveryCovers, let stack = panel.subviews.first {
            frame.size.height = min(bounds.height, stack.fittingSize.height + 32)
            frame.origin.y = bounds.maxY - frame.height
        }
        panel.frame = frame
    }

    /// The panel sits on the page's own canvas, in its text colour, with text buttons in its
    /// accent: the same panel every platform draws.
    func recolorRecovery() {
        guard let panel = recoveryPanel else { return }
        panel.layer?.backgroundColor = (chrome?.canvas ?? .windowBackgroundColor).cgColor
        func walk(_ view: NSView) {
            if let label = view as? NSTextField {
                let ink = chrome?.content ?? .labelColor
                label.textColor = label.accessibilityIdentifier() == Self.detailId ? ink.withAlphaComponent(0.72) : ink
            }
            if let button = view as? NSButton { button.contentTintColor = chrome?.accent ?? .controlAccentColor }
            view.subviews.forEach(walk)
        }
        walk(panel)
    }

    @objc private func recoveryAction(_ sender: NSButton) {
        guard sender.isEnabled else { return }
        sender.isEnabled = false
        if sender.tag != Self.keepWaiting {
            sender.followLanguage { $0.title = L10n.string("lx_gpu_recovery_retrying") }
        }
        gpuPageRetry(token)
    }

    @objc private func recoveryBack(_ sender: NSButton) {
        guard sender.isEnabled else { return }
        sender.isEnabled = false
        if !gpuPageBack(token) { sender.isEnabled = true }
    }
}
#endif
