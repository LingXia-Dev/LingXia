#if os(iOS)
import UIKit

/// VoiceOver's view of a GPU page: one element per semantic node of the presented frame.
/// The core decides roles, names, states and actions; this maps them to UIKit.
@MainActor
final class GpuAccessibility {
    private unowned let view: GpuPageView
    private var elements: [UInt32: GpuAccessibilityElement] = [:]
    private var order: [GpuAccessibilityElement]?

    init(view: GpuPageView) { self.view = view }

    /// Elements in reading order, rebuilt after the content changed.
    var list: [GpuAccessibilityElement] {
        if let order { return order }
        var seen = Set<UInt32>()
        var built: [GpuAccessibilityElement] = []
        func visit(_ id: UInt32) {
            guard seen.insert(id).inserted, let node = node(id) else { return }
            if node.visible {
                let element = elements[id] ?? GpuAccessibilityElement(page: view, id: id)
                element.apply(node)
                elements[id] = element
                built.append(element)
            }
            node.children.forEach(visit)
        }
        let roots = gpuPageSemanticRoots(view.token)
        for index in 0..<roots.len() { visit(roots.get(index: UInt(index)) ?? 0) }
        elements = elements.filter { seen.contains($0.key) }
        order = built
        return built
    }

    func node(_ id: UInt32) -> GpuFrameSemanticNode? {
        let json = gpuPageSemanticNode(view.token, id).toString()
        guard !json.isEmpty else { return nil }
        return try? JSONDecoder().decode(GpuFrameSemanticNode.self, from: Data(json.utf8))
    }

    func invalidate() { order = nil }

    /// An event from the core: kinds as `Shell::accessibility_event` documents.
    func event(kind: UInt8, id: UInt32, text: String) {
        switch kind {
        case 0, 2:
            invalidate()
            UIAccessibility.post(notification: .layoutChanged, argument: list.first { $0.id == id })
        case 5:
            invalidate()
        case 6:
            invalidate()
            UIAccessibility.post(notification: .layoutChanged, argument: nil)
        case 7, 8:
            // A polite region waits for current speech; an assertive one interrupts it.
            let spoken = NSAttributedString(
                string: text, attributes: [.accessibilitySpeechQueueAnnouncement: kind == 7])
            UIAccessibility.post(notification: .announcement, argument: spoken)
        default:
            break
        }
    }
}

/// One semantic node; actions go back to the core by node id.
final class GpuAccessibilityElement: UIAccessibilityElement {
    let id: UInt32
    private weak var page: GpuPageView?
    private var actions: [GpuFrameSemanticAction] = []
    private var scrollableHorizontally = false
    /// A read-only check: it shows its state, and activating it changes nothing.
    private var inert = false

    @MainActor init(page: GpuPageView, id: UInt32) {
        self.id = id
        self.page = page
        super.init(accessibilityContainer: page)
    }

    @MainActor func apply(_ node: GpuFrameSemanticNode) {
        accessibilityIdentifier = node.testId.isEmpty ? nil : node.testId
        accessibilityLabel = node.name.isEmpty ? (node.textField?.hint ?? node.text) : node.name
        accessibilityValue = Self.spokenValue(node)
        accessibilityTraits = Self.traits(node)
        inert = node.readOnly == true && node.textField == nil
        // UIKit has no `aria-controls` relation: a field driving a suggestion list says so.
        let suggests = ["list", "both"].contains(node.autocomplete ?? "") && !(node.controls ?? []).isEmpty
        let hint = [node.description, suggests ? L10n.string("lx_gpu_a11y_suggestions") : nil].compactMap { $0 }
        accessibilityHint = hint.isEmpty ? nil : hint.joined(separator: ", ")
        if node.bounds.count == 4 {
            accessibilityFrameInContainerSpace = CGRect(
                x: CGFloat(node.bounds[0]), y: CGFloat(node.bounds[1]),
                width: CGFloat(node.bounds[2]), height: CGFloat(node.bounds[3]))
        }
        actions = node.actions
        scrollableHorizontally = node.scroll?.horizontal ?? false
        accessibilityCustomActions = node.actions.compactMap { action in
            let kind = action.kind
            guard ["copy", "cut", "paste", "custom", "zoom-in", "zoom-out", "move-backward", "move-forward"].contains(kind)
            else { return nil }
            let name = action.label ?? Self.actionName(kind)
            return UIAccessibilityCustomAction(name: name) { [weak self] _ in
                MainActor.assumeIsolated { self?.perform(kind, index: action.index) ?? false }
            }
        }
    }

    private static func actionName(_ kind: String) -> String {
        switch kind {
        case "copy": return NSLocalizedString("Copy", comment: "")
        case "cut": return NSLocalizedString("Cut", comment: "")
        case "paste": return NSLocalizedString("Paste", comment: "")
        case "zoom-in": return L10n.string("lx_gpu_a11y_zoom_in")
        case "zoom-out": return L10n.string("lx_gpu_a11y_zoom_out")
        case "move-backward": return L10n.string("lx_gpu_a11y_move_backward")
        case "move-forward": return L10n.string("lx_gpu_a11y_move_forward")
        default: return kind
        }
    }

    /// The value, then the states UIKit has no trait for, in order: expanded, level, sort,
    /// current, read-only.
    private static func spokenValue(_ node: GpuFrameSemanticNode) -> String? {
        var phrases: [String] = []
        if let expanded = node.expanded {
            phrases.append(L10n.string(expanded ? "lx_gpu_a11y_expanded" : "lx_gpu_a11y_collapsed"))
        }
        if let level = node.level { phrases.append(L10n.string("lx_gpu_a11y_level", String(level))) }
        switch node.sort {
        case "ascending"?: phrases.append(L10n.string("lx_gpu_a11y_sorted_ascending"))
        case "descending"?: phrases.append(L10n.string("lx_gpu_a11y_sorted_descending"))
        default: break
        }
        switch node.current {
        case nil: break
        case "page"?: phrases.append(L10n.string("lx_gpu_a11y_current_page"))
        case "step"?: phrases.append(L10n.string("lx_gpu_a11y_current_step"))
        case "location"?: phrases.append(L10n.string("lx_gpu_a11y_current_location"))
        case "date"?: phrases.append(L10n.string("lx_gpu_a11y_current_date"))
        default: phrases.append(L10n.string("lx_gpu_a11y_current"))
        }
        if node.readOnly == true { phrases.append(L10n.string("lx_gpu_a11y_read_only")) }
        guard !phrases.isEmpty else { return value(node) }
        // VoiceOver words a bare checked code itself; joined with phrases it must be words already.
        let own = checkedState(node) ?? value(node)
        return ([own].compactMap { $0 } + phrases).joined(separator: ", ")
    }

    private static func checkedState(_ node: GpuFrameSemanticNode) -> String? {
        guard node.value == nil, node.textField == nil, node.range == nil else { return nil }
        if node.mixed == true { return L10n.string("lx_gpu_a11y_mixed") }
        guard let checked = node.checked else { return nil }
        if node.role == GpuSemantics.Role.switch.rawValue {
            return L10n.string(checked ? "lx_gpu_a11y_on" : "lx_gpu_a11y_off")
        }
        return L10n.string(checked ? "lx_gpu_a11y_checked" : "lx_gpu_a11y_not_checked")
    }

    private static func value(_ node: GpuFrameSemanticNode) -> String? {
        if let value = node.value { return value }
        if let field = node.textField { return field.secure ? nil : field.text }
        if let range = node.range { return String(format: "%g", range.value) }
        if node.mixed == true { return "2" }
        if let checked = node.checked { return checked ? "1" : "0" }
        return nil
    }

    /// Roles already reported as unmapped, so each is logged once.
    @MainActor private static var unmappedRoles = Set<String>()

    @MainActor private static func traits(_ node: GpuFrameSemanticNode) -> UIAccessibilityTraits {
        var traits: UIAccessibilityTraits = []
        // Exhaustive over the generated roles: a role the core adds fails this build until mapped.
        switch GpuSemantics.Role(rawValue: node.role) {
        // An editable combobox is a text field to VoiceOver; its hint names the suggestions.
        case .comboBox where node.textField != nil: break
        case .button, .comboBox, .radioButton: traits.insert(.button)
        case .checkBox, .switch:
            if #available(iOS 17.0, *) { traits.insert(.toggleButton) } else { traits.insert(.button) }
        case .link: traits.insert(.link)
        case .heading: traits.insert(.header)
        case .columnHeader, .rowHeader:
            traits.insert(.header)
            if node.clickable { traits.insert(.button) }
        case .image: traits.insert(.image)
        case .video: traits.formUnion([.image, .startsMediaSession])
        case .slider: traits.insert(.adjustable)
        case .text, .tooltip: traits.insert(.staticText)
        // A day of a month or a choice of a picker column: pressable, and selected when chosen.
        case .gridCell, .option, .menuItem: traits.insert(.button)
        // Composite items: pressable, selected or checked when chosen.
        case .tab, .treeItem, .menuItemCheckBox, .menuItemRadio: traits.insert(.button)
        case .grid, .listBox, .list, .listItem, .dialog, .alertDialog, .alert, .status, .group, .textField, .menu,
             .scrollView, .horizontalScrollView, .radioGroup, .tabList, .tabPanel, .toolbar, .tree, .row, .webView:
            break
        // As UIProgressView: no trait, its share spoken as the value.
        case .progressBar: traits.insert(.updatesFrequently)
        case nil:
            // A core newer than this adapter; a shipping host reads it as plain.
            if unmappedRoles.insert(node.role).inserted {
                LXLog.warn("unmapped semantic role \(node.role)", category: "Accessibility")
            }
        }
        if node.clickable, traits.isEmpty { traits.insert(.button) }
        if !node.enabled { traits.insert(.notEnabled) }
        if node.selected == true || (node.checked == true && node.mixed != true) { traits.insert(.selected) }
        if node.liveRegion != nil { traits.insert(.updatesFrequently) }
        return traits
    }

    @MainActor private func perform(_ kind: String, index: UInt64? = nil, argument: String = "") -> Bool {
        guard let page else { return false }
        let code: UInt8
        var number = 0.0
        var argument = argument
        switch kind {
        case "click": code = 2
        case "scroll-forward": code = 4
        case "scroll-backward": code = 5
        case "copy": code = 11
        case "cut": code = 12
        case "paste":
            code = 13
            argument = UIPasteboard.general.string ?? ""
        case "custom":
            code = 14
            number = Double(index ?? 0)
        case "zoom-in": code = 16
        case "zoom-out": code = 17
        case "move-backward": code = 18
        case "move-forward": code = 19
        default: return false
        }
        return gpuPageAccessibility(page.token, id, code, number, argument)
    }

    private func has(_ kind: String) -> Bool { actions.contains { $0.kind == kind } }

    override func accessibilityActivate() -> Bool {
        MainActor.assumeIsolated { !inert && perform("click") }
    }

    override func accessibilityIncrement() {
        MainActor.assumeIsolated { _ = perform("scroll-forward") }
    }

    override func accessibilityDecrement() {
        MainActor.assumeIsolated { _ = perform("scroll-backward") }
    }

    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        // A three-finger swipe up (or left, or "next") brings the following content in.
        let forward: Bool
        switch direction {
        case .up, .left, .next: forward = true
        default: forward = false
        }
        return MainActor.assumeIsolated {
            perform(forward ? "scroll-forward" : "scroll-backward")
        }
    }

    /// VoiceOver's two-finger scrub is a close request for the topmost dialog or popover.
    override func accessibilityPerformEscape() -> Bool {
        MainActor.assumeIsolated {
            guard let page else { return false }
            return gpuPageKey(page.token, 8, false, false)
        }
    }

    override func accessibilityElementDidBecomeFocused() {
        MainActor.assumeIsolated {
            guard let page else { return }
            _ = gpuPageAccessibility(page.token, id, 0, 0, "")
        }
    }

    override func accessibilityElementDidLoseFocus() {
        MainActor.assumeIsolated {
            guard let page else { return }
            _ = gpuPageAccessibility(page.token, id, 1, 0, "")
        }
    }
}
#endif
