import AppKit

/// Toolbar for simulator window - Xcode Simulator style
/// Floating toolbar with device selector and window controls. These are the simulator's own
/// controls, not the simulated app's chrome: the runtime name keeps them out of the host
/// chrome's navigation-bar area.
@MainActor
@objc(LXSimulatorDeviceControls)
public class SimulatorToolbar: NSView {
    
    // MARK: - Layout Constants
    
    public struct Layout {
        public static let height: CGFloat = 32
        public static let cornerRadius: CGFloat = 8
        public static let buttonSize: CGFloat = 12
        public static let buttonSpacing: CGFloat = 8
        public static let sideMargin: CGFloat = 10
    }
    
    // MARK: - UI Components

    private var centerStack: NSStackView!
    private var deviceSelector: RunnerDeviceSelectorControl!
    private var postureControl: NSSegmentedControl!
    private var closeButton: NSButton!
    private var minimizeButton: NSButton!
    private var rotateButton: NSButton!
    private var appearanceButton: NSButton!
    private var inspectButton: NSButton!
    private nonisolated(unsafe) var appearanceObserver: NSObjectProtocol?
    private var systemAppearanceObservation: NSKeyValueObservation?

    // MARK: - State

    public var onDeviceSelected: ((MobileDeviceSize) -> Void)?
    public var onPostureSelected: ((RunnerDevicePosture) -> Void)?
    public var onRotateClicked: (() -> Void)?

    private var inspectorHelp: NSPopover?
    private var isWebBrowserMode: Bool {
        ProcessInfo.processInfo.environment["LINGXIA_RUNNER_WEB_URL"] != nil
    }

    private var currentDevice: MobileDeviceSize = .defaultDevice
    private var currentPostures: [RunnerDevicePosture] = []

    // MARK: - Initialization

    init() {
        super.init(frame: .zero)
        setupUI()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        if let appearanceObserver {
            NotificationCenter.default.removeObserver(appearanceObserver)
        }
    }
    
    // MARK: - Setup
    
    private func setupUI() {
        wantsLayer = true
        layer?.backgroundColor = NSColor(white: 0.18, alpha: 0.98).cgColor
        layer?.cornerRadius = Layout.cornerRadius

        // Subtle shadow
        shadow = NSShadow()
        layer?.shadowColor = NSColor.black.cgColor
        layer?.shadowOpacity = 0.3
        layer?.shadowOffset = CGSize(width: 0, height: -1)
        layer?.shadowRadius = 4

        setupWindowButtons()
        setupRotateButton()
        setupInspectButton()
        setupAppearanceButton()
        setupDeviceSelector()
    }
    
    private func setupWindowButtons() {
        // Close button (red)
        closeButton = createWindowButton(color: NSColor(red: 1.0, green: 0.38, blue: 0.35, alpha: 1.0))
        closeButton.action = #selector(closeClicked)
        addSubview(closeButton)
        
        // Minimize button (yellow)  
        minimizeButton = createWindowButton(color: NSColor(red: 1.0, green: 0.74, blue: 0.22, alpha: 1.0))
        minimizeButton.action = #selector(minimizeClicked)
        addSubview(minimizeButton)
        
        NSLayoutConstraint.activate([
            closeButton.leadingAnchor.constraint(equalTo: leadingAnchor, constant: Layout.sideMargin),
            closeButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            closeButton.widthAnchor.constraint(equalToConstant: Layout.buttonSize),
            closeButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize),
            
            minimizeButton.leadingAnchor.constraint(equalTo: closeButton.trailingAnchor, constant: Layout.buttonSpacing),
            minimizeButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            minimizeButton.widthAnchor.constraint(equalToConstant: Layout.buttonSize),
            minimizeButton.heightAnchor.constraint(equalToConstant: Layout.buttonSize)
        ])
    }
    
    private func createWindowButton(color: NSColor) -> NSButton {
        let button = NSButton()
        button.translatesAutoresizingMaskIntoConstraints = false
        button.isBordered = false
        button.title = ""
        button.wantsLayer = true
        button.layer?.backgroundColor = color.cgColor
        button.layer?.cornerRadius = Layout.buttonSize / 2
        button.target = self
        return button
    }
    
    private func setupDeviceSelector() {
        deviceSelector = RunnerDeviceSelectorControl()
        deviceSelector.lineBreakMode = .byTruncatingTail
        deviceSelector.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        deviceSelector.onDeviceSelected = { [weak self] device in
            guard let self else { return }
            self.currentDevice = device
            self.onDeviceSelected?(device)
        }
        deviceSelector.setCurrentDevice(currentDevice)

        postureControl = NSSegmentedControl(
            labels: [],
            trackingMode: .selectOne,
            target: self,
            action: #selector(postureSegmentChanged(_:))
        )
        postureControl.controlSize = .mini
        postureControl.segmentStyle = .rounded
        postureControl.appearance = NSAppearance(named: .darkAqua)
        postureControl.translatesAutoresizingMaskIntoConstraints = false
        postureControl.setContentCompressionResistancePriority(.required, for: .horizontal)
        postureControl.isHidden = true
        postureControl.toolTip = "Fold posture"
        postureControl.setAccessibilityLabel("Fold posture")

        centerStack = NSStackView(views: [deviceSelector, postureControl])
        centerStack.orientation = .horizontal
        centerStack.alignment = .centerY
        centerStack.spacing = 8
        centerStack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(centerStack)

        let centerX = centerStack.centerXAnchor.constraint(equalTo: centerXAnchor)
        centerX.priority = .defaultHigh

        NSLayoutConstraint.activate([
            centerX,
            centerStack.centerYAnchor.constraint(equalTo: centerYAnchor),
            centerStack.leadingAnchor.constraint(greaterThanOrEqualTo: minimizeButton.trailingAnchor, constant: 8),
            centerStack.trailingAnchor.constraint(lessThanOrEqualTo: appearanceButton.leadingAnchor, constant: -8),
        ])

        refreshPostureControl(for: currentDevice)
    }

    private func refreshPostureControl(for device: MobileDeviceSize) {
        guard let postureControl else { return }
        let postures = device.postures ?? []
        currentPostures = postures
        guard !postures.isEmpty else {
            postureControl.segmentCount = 0
            postureControl.isHidden = true
            return
        }

        postureControl.segmentCount = postures.count
        for (index, posture) in postures.enumerated() {
            postureControl.setLabel(posture.label, forSegment: index)
        }
        let activeId = device.activePosture?.id ?? device.defaultPosture?.id
        let selectedIndex = postures.firstIndex(where: { $0.id == activeId }) ?? 0
        postureControl.selectedSegment = selectedIndex
        postureControl.isHidden = false
    }
    
    private func setupInspectButton() {
        inspectButton = NSButton()
        let config = NSImage.SymbolConfiguration(pointSize: 13, weight: .semibold)
        let label = isWebBrowserMode ? "Web Inspector" : "LingXia Inspector"
        let image = NSImage(systemSymbolName: "gearshape", accessibilityDescription: label)?
            .withSymbolConfiguration(config)
        inspectButton.image = image
        inspectButton.imagePosition = .imageOnly
        inspectButton.title = ""
        inspectButton.isBordered = false
        inspectButton.bezelStyle = .regularSquare
        inspectButton.target = self
        inspectButton.action = #selector(inspectClicked)
        inspectButton.contentTintColor = NSColor.white.withAlphaComponent(0.7)
        inspectButton.toolTip = isWebBrowserMode ? "Web Inspector" : "LingXia Inspector (⌘⌥I)"
        inspectButton.translatesAutoresizingMaskIntoConstraints = false
        addSubview(inspectButton)

        NSLayoutConstraint.activate([
            inspectButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -Layout.sideMargin),
            inspectButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            rotateButton.trailingAnchor.constraint(equalTo: inspectButton.leadingAnchor, constant: -6),
            rotateButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            rotateButton.widthAnchor.constraint(equalToConstant: 24),
            rotateButton.heightAnchor.constraint(equalToConstant: 24),
        ])
    }

    private func setupRotateButton() {
        rotateButton = NSButton()
        // Rotate uses the shared icon_rotate asset (single source for macOS + Windows),
        // not a macOS-only SF Symbol; isTemplate lets contentTintColor recolor it.
        let image = RunnerSupport.Assets.image(named: "icon_rotate", size: CGSize(width: 15, height: 15))
        image?.isTemplate = true
        rotateButton.image = image
        rotateButton.imagePosition = .imageOnly
        rotateButton.title = ""
        rotateButton.isBordered = false
        rotateButton.bezelStyle = .regularSquare
        rotateButton.target = self
        rotateButton.action = #selector(rotateClicked)
        rotateButton.contentTintColor = NSColor.white.withAlphaComponent(0.7)
        rotateButton.toolTip = "Rotate device"
        rotateButton.translatesAutoresizingMaskIntoConstraints = false
        addSubview(rotateButton)
    }

    private func setupAppearanceButton() {
        appearanceButton = NSButton()
        appearanceButton.imagePosition = .imageOnly
        appearanceButton.title = ""
        appearanceButton.isBordered = false
        appearanceButton.bezelStyle = .regularSquare
        appearanceButton.target = self
        appearanceButton.action = #selector(appearanceClicked)
        appearanceButton.contentTintColor = NSColor.white.withAlphaComponent(0.7)
        appearanceButton.translatesAutoresizingMaskIntoConstraints = false
        addSubview(appearanceButton)

        NSLayoutConstraint.activate([
            appearanceButton.trailingAnchor.constraint(equalTo: rotateButton.leadingAnchor, constant: -6),
            appearanceButton.centerYAnchor.constraint(equalTo: centerYAnchor),
            appearanceButton.widthAnchor.constraint(equalToConstant: 24),
            appearanceButton.heightAnchor.constraint(equalToConstant: 24),
        ])

        refreshAppearanceButton()
        systemAppearanceObservation = NSApp.observe(\.effectiveAppearance) { [weak self] _, _ in
            Task { @MainActor [weak self] in self?.refreshAppearanceButton() }
        }
        // The CLI (`lxdev simulate set`) and the selector menu change the same
        // state; keep the toolbar icon honest whatever the entry point.
        appearanceObserver = NotificationCenter.default.addObserver(
            forName: RunnerApp.appearanceDidChange,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.refreshAppearanceButton() }
        }
    }

    /// The simulated screen is effectively dark right now — the pin when one
    /// is set, the host OS otherwise.
    private func effectiveDark() -> Bool {
        switch RunnerApp.shared.simulatedAppearance {
        case .light: return false
        case .dark: return true
        case .auto:
            return NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        }
    }

    private func refreshAppearanceButton() {
        // Two icons only: the button shows what the screen currently renders
        // and one click flips it. "Follow system" stays in the selector menu
        // (and `lxdev simulate set --appearance auto`).
        let dark = effectiveDark()
        // Shared design icons (single source for macOS + Windows), like rotate —
        // never macOS-only SF Symbols.
        let assetName = dark ? "icon_appearance_dark" : "icon_appearance_light"
        let image = RunnerSupport.Assets.image(named: assetName, size: CGSize(width: 15, height: 15))
        image?.isTemplate = true
        appearanceButton.image = image
        let mode = RunnerApp.shared.simulatedAppearance == .auto ? "auto" : "pinned"
        let current = dark ? "Dark" : "Light"
        let next = dark ? "Light" : "Dark"
        appearanceButton.toolTip = "Appearance: \(current) (\(mode)) — click for \(next)"
    }

    // MARK: - Actions

    @objc private func appearanceClicked() {
        // Always a visible flip: pin the opposite of what the screen shows.
        RunnerApp.shared.setAppearance(effectiveDark() ? .light : .dark)
    }

    /// Open the standalone LingXia Inspector window (or Safari Web Inspector guidance in `--web-url` browser mode).
    @objc private func inspectClicked() {
        if isWebBrowserMode {
            if let shown = inspectorHelp, shown.isShown {
                shown.close()
                return
            }
            let popover = NSPopover()
            popover.behavior = .transient
            let help = InspectorHelpViewController()
            help.onOpenSafari = { [weak popover] in popover?.close() }
            popover.contentViewController = help
            popover.show(relativeTo: inspectButton.bounds, of: inspectButton, preferredEdge: .minY)
            inspectorHelp = popover
            return
        }
        InspectorWindowController.shared.show()
    }

    @objc private func postureSegmentChanged(_ sender: NSSegmentedControl) {
        let index = sender.selectedSegment
        guard index >= 0, index < currentPostures.count else { return }
        onPostureSelected?(currentPostures[index])
    }

    @objc private func rotateClicked() {
        onRotateClicked?()
    }

    @objc private func closeClicked() {
        // The simulator's red dot closes the simulator: quit the runner cleanly
        // rather than just closing the window (which left it alive in the dock).
        NSApp.terminate(nil)
    }

    @objc private func minimizeClicked() {
        window?.miniaturize(nil)
    }
    
    // MARK: - Public API

    public func setCurrentDevice(_ device: MobileDeviceSize) {
        currentDevice = device
        deviceSelector.setCurrentDevice(device)
        refreshPostureControl(for: device)
        rotateButton?.isEnabled = device.supportsOrientation
        rotateButton?.contentTintColor = device.supportsOrientation
            ? NSColor.white.withAlphaComponent(0.7)
            : NSColor.white.withAlphaComponent(0.25)
    }
}
