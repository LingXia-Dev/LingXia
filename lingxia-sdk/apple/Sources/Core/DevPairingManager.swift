#if os(iOS)
import Darwin
import Foundation
import Security
import UIKit

extension Notification.Name {
    static let lingxiaDevPairingStatusDidChange = Notification.Name("lingxiaDevPairingStatusDidChange")
    static let lingxiaDevPairingDiscoveredDidChange = Notification.Name("lingxiaDevPairingDiscoveredDidChange")
}

// MARK: - Dynamic C FFI bindings (present ONLY in `dev-bridge` builds)

private typealias InitStorageFn = @convention(c) (UnsafePointer<CChar>?, (@convention(c) (UnsafePointer<UInt8>?, Int) -> Void)?) -> Void
private typealias SetStringFn = @convention(c) (UnsafePointer<CChar>?) -> Void
private typealias SetStatusCbFn = @convention(c) ((@convention(c) (UInt8) -> Void)?) -> Void
private typealias SnapshotFn = @convention(c) () -> UnsafeMutablePointer<CChar>?
private typealias UpdateDiscoveredFn = @convention(c) (UnsafePointer<CChar>?) -> Int32
private typealias UnpairFn = @convention(c) (UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?
private typealias VoidFn = @convention(c) () -> Void
private typealias FreeStringFn = @convention(c) (UnsafeMutablePointer<CChar>?) -> Void

private func resolveSymbol<T>(_ name: String, as type: T.Type) -> T? {
    guard let sym = dlsym(UnsafeMutableRawPointer(bitPattern: -2), name) else { return nil }
    return unsafeBitCast(sym, to: T.self)
}

private let kKeychainAccount = "dev-pairing-state"
private func keychainService() -> String {
    "com.lingxia.dev.pairing.\(Bundle.main.bundleIdentifier ?? "host")"
}

private func readKeychainState() -> String? {
    let query: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: keychainService(),
        kSecAttrAccount as String: kKeychainAccount,
        kSecReturnData as String: true,
        kSecMatchLimit as String: kSecMatchLimitOne,
    ]
    var item: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &item)
    guard status == errSecSuccess, let data = item as? Data else { return nil }
    return String(data: data, encoding: .utf8)
}

private func writeKeychainState(_ value: String) {
    guard let data = value.data(using: .utf8) else { return }
    let query: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: keychainService(),
        kSecAttrAccount as String: kKeychainAccount,
    ]
    let attrs: [String: Any] = [
        kSecValueData as String: data,
        kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
    ]
    let status = SecItemUpdate(query as CFDictionary, attrs as CFDictionary)
    if status == errSecItemNotFound {
        var addQuery = query
        for (k, v) in attrs { addQuery[k] = v }
        SecItemAdd(addQuery as CFDictionary, nil)
    }
}

private let cWriteKeychain: @convention(c) (UnsafePointer<UInt8>?, Int) -> Void = { ptr, len in
    guard let ptr, len > 0 else { return }
    let data = Data(bytes: ptr, count: len)
    if let text = String(data: data, encoding: .utf8) {
        writeKeychainState(text)
    }
}

private let cStatusChanged: @convention(c) (UInt8) -> Void = { status in
    DispatchQueue.main.async {
        NotificationCenter.default.post(
            name: .lingxiaDevPairingStatusDidChange,
            object: nil,
            userInfo: ["status": Int(status)]
        )
    }
}

// MARK: - Wire Models

struct DevPairingSnapshot: Decodable, Sendable {
    let status: String
    let hostId: String?
    let deviceId: String
    let pairedClis: [PairedCliInfo]
    let discoveredClis: [DiscoveredCliInfo]
    let lastError: String?
    let activePin: String?
    let pinStatus: String?
    let pinExpiresInSecs: UInt64?
}

struct PairedCliInfo: Decodable, Sendable {
    let cliId: String
    let label: String?
    let lastAddr: String?
    let pairedAtMs: UInt64
}

struct DiscoveredCliInfo: Decodable, Sendable {
    let serviceName: String
    let cliId: String
    let hostId: String
    let project: String
    let protocolVersion: UInt32
    let pairingOpen: Bool
    let addrs: [String]
    let port: UInt16
}

struct DevPairingOpResult: Decodable, Sendable {
    let ok: Bool
    let cliId: String?
    let lastAddr: String?
    let error: String?
}

// MARK: - DevPairingManager

final class DevPairingManager: NSObject, NetServiceBrowserDelegate, NetServiceDelegate, @unchecked Sendable {
    static let shared = DevPairingManager()

    private let initStorageFn = resolveSymbol("lingxia_dev_pairing_init_storage", as: InitStorageFn.self)
    private let setDeviceNameFn = resolveSymbol("lingxia_dev_pairing_set_device_name", as: SetStringFn.self)
    private let setStatusCbFn = resolveSymbol("lingxia_dev_pairing_set_status_callback", as: SetStatusCbFn.self)
    private let snapshotFn = resolveSymbol("lingxia_dev_pairing_snapshot", as: SnapshotFn.self)
    private let updateDiscoveredFn = resolveSymbol("lingxia_dev_pairing_update_discovered", as: UpdateDiscoveredFn.self)
    private let removeDiscoveredFn = resolveSymbol("lingxia_dev_pairing_remove_discovered", as: SetStringFn.self)
    private let unpairFn = resolveSymbol("lingxia_dev_pairing_unpair", as: UnpairFn.self)
    private let startPinFn = resolveSymbol("lingxia_dev_pairing_start_pin", as: SnapshotFn.self)
    private let cancelPinFn = resolveSymbol("lingxia_dev_pairing_cancel_pin", as: VoidFn.self)
    private let freeStringFn = resolveSymbol("lingxia_dev_pairing_free_string", as: FreeStringFn.self)

    private var bootstrapped = false
    private var browsing = false
    private var browser: NetServiceBrowser?
    private var resolvingServices: Set<NetService> = []

    /// True ONLY in `dev-bridge` builds; always false in release builds.
    var isAvailable: Bool { initStorageFn != nil }

    /// Load Keychain pairing state into Rust BEFORE pre-init bundle prefetch runs.
    func bootstrapBeforePrefetch() {
        guard isAvailable, !bootstrapped else { return }
        bootstrapped = true
        let initial = readKeychainState()
        if let initial {
            initial.withCString { initStorageFn?($0, cWriteKeychain) }
        } else {
            initStorageFn?(nil, cWriteKeychain)
        }
        Task { @MainActor [weak self] in
            let name = UIDevice.current.name
            name.withCString { self?.setDeviceNameFn?($0) }
        }
        setStatusCbFn?(cStatusChanged)
    }

    /// Start browsing `_lingxia-dev._tcp` in the background AFTER app startup so
    /// iOS's Local Network permission prompt never blocks cold launch.
    func startBrowsing() {
        guard isAvailable, !browsing else { return }
        browsing = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            let b = NetServiceBrowser()
            b.delegate = self
            b.searchForServices(ofType: "_lingxia-dev._tcp.", inDomain: "local.")
            self.browser = b
        }
    }

    func snapshot() -> DevPairingSnapshot? {
        guard let fn = snapshotFn, let raw = fn() else { return nil }
        defer { freeStringFn?(raw) }
        let json = String(cString: raw)
        return try? JSONDecoder().decode(DevPairingSnapshot.self, from: Data(json.utf8))
    }

    func unpair(cliId: String, completion: @escaping @Sendable (DevPairingOpResult) -> Void) {
        guard let fn = unpairFn else { return }
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let raw = cliId.withCString { fn($0) }
            let result = self?.decodeOpResult(raw) ?? DevPairingOpResult(ok: false, cliId: nil, lastAddr: nil, error: "Unpair failed")
            DispatchQueue.main.async { completion(result) }
        }
    }

    func refreshBrowsing() {
        guard isAvailable else { return }
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.browser?.stop()
            for svc in self.resolvingServices {
                svc.stopMonitoring()
                svc.stop()
            }
            self.resolvingServices.removeAll()
            let b = NetServiceBrowser()
            b.delegate = self
            b.searchForServices(ofType: "_lingxia-dev._tcp.", inDomain: "local.")
            self.browser = b
            self.browsing = true
        }
    }

    func startPin() -> String {
        refreshBrowsing()
        guard let fn = startPinFn, let raw = fn() else { return "" }
        defer { freeStringFn?(raw) }
        return String(cString: raw)
    }

    func cancelPin() {
        cancelPinFn?()
    }

    @MainActor
    func presentPairingPanel(from presenter: UIViewController?) {
        guard isAvailable else { return }
        let target = presenter ?? Self.topViewController()
        guard let target else { return }
        let status = snapshot()?.status ?? "unpaired"
        let vc = DevPairingCardViewController(initialPairingMode: status == "unpaired")
        vc.modalPresentationStyle = .overFullScreen
        vc.modalTransitionStyle = .crossDissolve
        target.present(vc, animated: true)
    }

    private func decodeOpResult(_ raw: UnsafeMutablePointer<CChar>?) -> DevPairingOpResult {
        guard let raw else {
            return DevPairingOpResult(ok: false, cliId: nil, lastAddr: nil, error: "Empty response")
        }
        defer { freeStringFn?(raw) }
        let str = String(cString: raw)
        return (try? JSONDecoder().decode(DevPairingOpResult.self, from: Data(str.utf8)))
            ?? DevPairingOpResult(ok: false, cliId: nil, lastAddr: nil, error: str)
    }

    // MARK: - NetServiceBrowserDelegate & NetServiceDelegate

    func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        resolvingServices.insert(service)
        service.delegate = self
        service.startMonitoring()
        service.resolve(withTimeout: 5.0)
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didRemove service: NetService, moreComing: Bool) {
        service.stopMonitoring()
        resolvingServices.remove(service)
        service.name.withCString { removeDiscoveredFn?($0) }
        NotificationCenter.default.post(name: .lingxiaDevPairingDiscoveredDidChange, object: nil)
    }

    func netServiceDidResolveAddress(_ sender: NetService) {
        publishService(sender, txtOverride: nil)
    }

    func netService(_ sender: NetService, didUpdateTXTRecord data: Data) {
        publishService(sender, txtOverride: data)
    }

    private func publishService(_ sender: NetService, txtOverride: Data?) {
        guard sender.port > 0 else { return }
        let txtData = txtOverride ?? sender.txtRecordData() ?? Data()
        let txtDict = NetService.dictionary(fromTXTRecord: txtData)
        func txt(_ key: String) -> String {
            guard let data = txtDict[key] else { return "" }
            return String(data: data, encoding: .utf8) ?? ""
        }
        var addrs: [String] = []
        let txtIp = txt("ip")
        if !txtIp.isEmpty {
            addrs.append(txtIp)
        }
        for addrData in sender.addresses ?? [] {
            if let ip = Self.ipString(from: addrData), !addrs.contains(ip) {
                addrs.append(ip)
            }
        }
        if let host = sender.hostName?.trimmingCharacters(in: CharacterSet(charactersIn: ".")),
           !host.isEmpty,
           !addrs.contains(host) {
            addrs.append(host)
        }
        guard !addrs.isEmpty else { return }
        let payload: [String: Any] = [
            "serviceName": sender.name,
            "cliId": txt("cli"),
            "hostId": txt("host"),
            "project": txt("project"),
            "protocolVersion": Int(txt("v")) ?? 0,
            "pairingOpen": txt("pair") == "1",
            "addrs": addrs,
            "port": sender.port,
        ]
        if let data = try? JSONSerialization.data(withJSONObject: payload),
           let json = String(data: data, encoding: .utf8) {
            json.withCString { _ = updateDiscoveredFn?($0) }
            NotificationCenter.default.post(name: .lingxiaDevPairingDiscoveredDidChange, object: nil)
        }
    }

    private static func ipString(from data: Data) -> String? {
        data.withUnsafeBytes { raw -> String? in
            guard let sa = raw.baseAddress?.assumingMemoryBound(to: sockaddr.self) else { return nil }
            var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            let len = socklen_t(data.count)
            guard getnameinfo(sa, len, &host, socklen_t(host.count), nil, 0, NI_NUMERICHOST) == 0 else {
                return nil
            }
            let str = host.withUnsafeBufferPointer { buf -> String in
                guard let base = buf.baseAddress else { return "" }
                return String(cString: base)
            }
            // Skip link-local IPv6 scope suffixes when IPv4 is available.
            if str.hasPrefix("fe80:") { return nil }
            return str
        }
    }

    @MainActor
    private static func topViewController() -> UIViewController? {
        let scene = UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .first { $0.activationState == .foregroundActive }
            ?? UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        let window = scene?.windows.first { $0.windowLevel == .normal && !$0.isHidden }
        var vc = window?.rootViewController
        while let presented = vc?.presentedViewController {
            vc = presented
        }
        return vc
    }
}

@MainActor
private final class DevPairingCardViewController: UIViewController {
    private var pairingMode: Bool
    private let initialPairedCount: Int
    private var currentPairedCliId = ""
    private var pollTimer: Timer?

    private let titleLabel = UILabel()
    private let errorLabel = UILabel()
    private let pinLabel = UILabel()
    private let statusLabel = UILabel()
    private let pairNewButton = UIButton(type: .system)
    private let unpairButton = UIButton(type: .system)
    private let closeButton = UIButton(type: .system)

    init(initialPairingMode: Bool) {
        self.pairingMode = initialPairingMode
        self.initialPairedCount = DevPairingManager.shared.snapshot()?.pairedClis.count ?? 0
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor.black.withAlphaComponent(0.35)
        let backdropTap = UITapGestureRecognizer(target: self, action: #selector(backdropTapped(_:)))
        view.addGestureRecognizer(backdropTap)

        let card = UIView()
        card.translatesAutoresizingMaskIntoConstraints = false
        card.backgroundColor = .white
        card.layer.cornerRadius = 24

        titleLabel.font = .systemFont(ofSize: 17, weight: .medium)
        titleLabel.textColor = UIColor(red: 17 / 255, green: 24 / 255, blue: 39 / 255, alpha: 1)

        errorLabel.font = .systemFont(ofSize: 12)
        errorLabel.textColor = UIColor(red: 220 / 255, green: 38 / 255, blue: 38 / 255, alpha: 1)
        errorLabel.numberOfLines = 0

        pinLabel.font = .monospacedSystemFont(ofSize: 34, weight: .bold)
        pinLabel.textColor = UIColor(red: 17 / 255, green: 24 / 255, blue: 39 / 255, alpha: 1)
        pinLabel.textAlignment = .center
        pinLabel.text = "--- ---"

        statusLabel.font = .systemFont(ofSize: 13)
        statusLabel.textColor = UIColor(red: 107 / 255, green: 114 / 255, blue: 128 / 255, alpha: 1)
        statusLabel.textAlignment = .center
        statusLabel.numberOfLines = 0
        statusLabel.text = "Searching Wi-Fi…"

        Self.stylePill(pairNewButton, title: "Pair new host",
                       bg: UIColor(red: 37 / 255, green: 99 / 255, blue: 235 / 255, alpha: 1),
                       fg: .white)
        pairNewButton.addTarget(self, action: #selector(pairNewTapped), for: .touchUpInside)

        Self.stylePill(unpairButton, title: "Unpair",
                       bg: UIColor(red: 254 / 255, green: 226 / 255, blue: 226 / 255, alpha: 1),
                       fg: UIColor(red: 220 / 255, green: 38 / 255, blue: 38 / 255, alpha: 1))
        unpairButton.addTarget(self, action: #selector(unpairTapped), for: .touchUpInside)

        Self.stylePill(closeButton, title: "Close",
                       bg: UIColor(red: 229 / 255, green: 231 / 255, blue: 235 / 255, alpha: 1),
                       fg: UIColor(red: 17 / 255, green: 24 / 255, blue: 39 / 255, alpha: 1))
        closeButton.addTarget(self, action: #selector(closeTapped), for: .touchUpInside)

        let stack = UIStackView(arrangedSubviews: [
            titleLabel, errorLabel, pinLabel, statusLabel, pairNewButton, unpairButton, closeButton
        ])
        stack.translatesAutoresizingMaskIntoConstraints = false
        stack.axis = .vertical
        stack.spacing = 12
        stack.setCustomSpacing(16, after: titleLabel)
        stack.setCustomSpacing(4, after: pinLabel)

        card.addSubview(stack)
        view.addSubview(card)
        card.tag = 991
        NSLayoutConstraint.activate([
            card.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            card.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            card.widthAnchor.constraint(equalToConstant: 310),
            stack.topAnchor.constraint(equalTo: card.topAnchor, constant: 20),
            stack.bottomAnchor.constraint(equalTo: card.bottomAnchor, constant: -20),
            stack.leadingAnchor.constraint(equalTo: card.leadingAnchor, constant: 20),
            stack.trailingAnchor.constraint(equalTo: card.trailingAnchor, constant: -20),
            pairNewButton.heightAnchor.constraint(equalToConstant: 40),
            unpairButton.heightAnchor.constraint(equalToConstant: 40),
            closeButton.heightAnchor.constraint(equalToConstant: 40),
        ])

        if pairingMode {
            enterPinMode()
        } else if let snap = DevPairingManager.shared.snapshot() {
            applySnapshot(snap)
        }

        pollTimer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.tick() }
        }
    }

    private static func stylePill(_ btn: UIButton, title: String, bg: UIColor, fg: UIColor) {
        btn.setTitle(title, for: .normal)
        btn.setTitleColor(fg, for: .normal)
        btn.titleLabel?.font = .systemFont(ofSize: 15, weight: .medium)
        btn.backgroundColor = bg
        btn.layer.cornerRadius = 20
    }

    private func enterPinMode() {
        pairingMode = true
        let pin = DevPairingManager.shared.startPin()
        if !pin.isEmpty { pinLabel.text = pin }
        statusLabel.text = "Searching Wi-Fi…"
        if let snap = DevPairingManager.shared.snapshot() { applySnapshot(snap) }
    }

    private func tick() {
        guard let snap = DevPairingManager.shared.snapshot() else { return }
        if pairingMode && snap.pairedClis.count > initialPairedCount && snap.activePin == nil {
            closeCard(cancelPin: false)
            return
        }
        applySnapshot(snap)
    }

    private func applySnapshot(_ snap: DevPairingSnapshot) {
        titleLabel.text = pairingMode ? "Dev · Pair" : "Dev · \(snap.status.capitalized)"
        if pairingMode {
            errorLabel.isHidden = true
            pairNewButton.isHidden = true
            unpairButton.isHidden = true
            pinLabel.isHidden = false
            statusLabel.isHidden = false
            if let p = snap.activePin, !p.isEmpty { pinLabel.text = p }
            if let s = snap.pinStatus, !s.isEmpty { statusLabel.text = s }
        } else {
            pinLabel.isHidden = true
            statusLabel.isHidden = true
            pairNewButton.isHidden = false
            if let err = snap.lastError, !err.isEmpty {
                errorLabel.text = err
                errorLabel.isHidden = false
            } else {
                errorLabel.isHidden = true
            }
            if let cli = snap.pairedClis.first {
                currentPairedCliId = cli.cliId
                let name = (cli.label?.isEmpty == false) ? cli.label! : String(cli.cliId.prefix(8))
                unpairButton.setTitle("Unpair \(name)", for: .normal)
                unpairButton.isHidden = false
            } else {
                currentPairedCliId = ""
                unpairButton.isHidden = true
            }
        }
    }

    @objc private func pairNewTapped() { enterPinMode() }

    @objc private func unpairTapped() {
        let id = currentPairedCliId
        if !id.isEmpty {
            DevPairingManager.shared.unpair(cliId: id) { _ in }
        }
        closeCard(cancelPin: false)
    }

    @objc private func closeTapped() { closeCard(cancelPin: pairingMode) }

    @objc private func backdropTapped(_ gr: UITapGestureRecognizer) {
        if let card = view.viewWithTag(991) {
            let pt = gr.location(in: card)
            if card.bounds.contains(pt) { return }
        }
        closeCard(cancelPin: pairingMode)
    }

    private func closeCard(cancelPin: Bool) {
        pollTimer?.invalidate()
        pollTimer = nil
        if cancelPin { DevPairingManager.shared.cancelPin() }
        dismiss(animated: true)
    }
}

#endif
