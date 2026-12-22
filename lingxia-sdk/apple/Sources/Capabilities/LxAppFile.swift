#if os(iOS)
import FileProvider
import Foundation
import QuickLook
import UIKit
import UniformTypeIdentifiers
import CLingXiaRustAPI

private func allFileContentTypes() -> [UTType] {
    [.item, .data]
}

@MainActor
enum LxAppFile {
    fileprivate static var previewCoordinator: IOSDocumentPreviewCoordinator?
    fileprivate static var pickerCoordinator: IOSDocumentPickerCoordinator?
    fileprivate static var localChooserCoordinator: IOSLocalFileChooserCoordinator?
    private static var securityScopedFileURLs: [String: URL] = [:]
    /// Picked directories keep their security-scoped access open: the runtime
    /// reads them through plain file APIs long after the picker returns, and
    /// the grant is only honored while access is started.
    private static var heldDirectoryURLs: [String: URL] = [:]

    @discardableResult
    static func reviewDocument(path: String, mimeType: String?, showMenu: Bool = true) -> Bool {
        let fileURL = URL(fileURLWithPath: path)
        return withSecurityScopedAccess(path: path) {
            guard FileManager.default.fileExists(atPath: fileURL.path) else {
                return false
            }

            guard let presenter = LxApp.topViewController() else {
                return false
            }

            let coordinator = IOSDocumentPreviewCoordinator(fileURL: fileURL, showMenu: showMenu)
            previewCoordinator = coordinator
            return coordinator.present(from: presenter)
        }
    }

    @discardableResult
    static func openExternal(path: String, mimeType: String?, showMenu: Bool = true) -> Bool {
        let fileURL = URL(fileURLWithPath: path)
        return withSecurityScopedAccess(path: path) {
            guard FileManager.default.fileExists(atPath: fileURL.path) else {
                return false
            }

            guard let presenter = LxApp.topViewController() else {
                return false
            }

            let controller = UIDocumentInteractionController(url: fileURL)
            if let mimeType, !mimeType.isEmpty {
                controller.uti = mimeType
            }
            // Hold a strong reference until the interaction finishes
            previewCoordinator = nil
            return controller.presentOpenInMenu(from: .zero, in: presenter.view, animated: true)
        }
    }

    static func withSecurityScopedAccess<T>(path: String, _ body: () -> T) -> T {
        guard let url = securityScopedFileURLs[path] else {
            return body()
        }
        let accessed = url.startAccessingSecurityScopedResource()
        defer {
            if accessed {
                url.stopAccessingSecurityScopedResource()
            }
        }
        return body()
    }

    fileprivate static func registerSecurityScopedURL(_ url: URL) {
        securityScopedFileURLs[url.path] = url
    }

    fileprivate static func holdDirectoryAccess(_ url: URL) {
        guard heldDirectoryURLs[url.path] == nil,
              url.startAccessingSecurityScopedResource() else {
            return
        }
        heldDirectoryURLs[url.path] = url
    }

    private static var fileHandleCoordinator: IOSFileHandlePickerCoordinator?

    @discardableResult
    static func fileHandleCall(
        callbackId: UInt64,
        op: String,
        argsJson: String
    ) -> Bool {
        guard let argsData = argsJson.data(using: .utf8),
              let args = (try? JSONSerialization.jsonObject(with: argsData)) as? [String: Any] else {
            emitFileHandleError(callbackId, code: "E_INVALID_ARG", reason: nil, message: "invalid argsJson")
            return true
        }
        switch op {
        case "open":
            // Checked before the coordinator is replaced, so a pending one keeps its answer.
            if SystemPickerGate.isOpen {
                emitFileHandleError(callbackId, code: "E_INVALID_STATE", reason: "pickerOpen", message: "a system picker is already open")
                return true
            }
            guard let presenter = LxApp.topViewController() else {
                emitFileHandleError(callbackId, code: "E_IO", reason: nil, message: "no presenter")
                return true
            }
            let filters = args["filters"] as? [String] ?? []
            let startIn = args["startIn"] as? String ?? ""
            let contentTypes = filters.compactMap { ext -> UTType? in
                let clean = ext.trimmingCharacters(in: CharacterSet(charactersIn: ". ")).lowercased()
                return clean.isEmpty ? nil : UTType(filenameExtension: clean)
            }
            let coord = IOSFileHandlePickerCoordinator(
                mode: .open(contentTypes: contentTypes, startIn: startIn),
                callbackId: callbackId
            )
            fileHandleCoordinator = coord
            return coord.present(from: presenter)
        case "save":
            // Checked before the coordinator is replaced, so a pending one keeps its answer.
            if SystemPickerGate.isOpen {
                emitFileHandleError(callbackId, code: "E_INVALID_STATE", reason: "pickerOpen", message: "a system picker is already open")
                return true
            }
            guard let presenter = LxApp.topViewController() else {
                emitFileHandleError(callbackId, code: "E_IO", reason: nil, message: "no presenter")
                return true
            }
            let suggestedName = (args["suggestedName"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? "untitled"
            let payloadPath = args["payloadPath"] as? String ?? ""
            let startIn = args["startIn"] as? String ?? ""
            let coord = IOSFileHandlePickerCoordinator(
                mode: .save(suggestedName: suggestedName, payloadPath: payloadPath, startIn: startIn),
                callbackId: callbackId
            )
            fileHandleCoordinator = coord
            return coord.present(from: presenter)
        case "stat", "read", "replace":
            let grant = args["grant"] as? String ?? ""
            let destPath = args["destPath"] as? String ?? ""
            let srcPath = args["srcPath"] as? String ?? ""
            let maxBytes = (args["maxBytes"] as? NSNumber)?.uint64Value ?? (16 * 1024 * 1024)
            DispatchQueue.global(qos: .userInitiated).async {
                handleFileHandleIO(
                    callbackId: callbackId,
                    op: op,
                    grant: grant,
                    destPath: destPath,
                    srcPath: srcPath,
                    maxBytes: maxBytes
                )
            }
            return true
        default:
            emitFileHandleError(callbackId, code: "E_NOT_SUPPORTED", reason: nil, message: "unknown op \(op)")
            return true
        }
    }

    fileprivate static func clearFileHandleCoordinator(_ coordinator: IOSFileHandlePickerCoordinator) {
        if fileHandleCoordinator === coordinator {
            fileHandleCoordinator = nil
        }
    }

    @discardableResult
    static func chooseFile(
        title: String,
        startIn: String,
        multiple: Bool,
        filtersJson: String,
        callbackId: UInt64
    ) -> Bool {
        if SystemPickerGate.isOpen {
            let _ = onCallback(callbackId, false, SystemPickerGate.pickerOpenCode)
            return false
        }
        guard let presenter = LxApp.topViewController() else {
            let _ = onCallback(callbackId, false, "1000")
            return false
        }

        let filterSpec = IOSLocalFileFilterSpec(filtersJson: filtersJson)
        if !multiple, let rootURL = resolveLocalChooserRoot(startIn) {
            let coordinator = IOSLocalFileChooserCoordinator(
                mode: .file(filterSpec: filterSpec),
                rootURL: rootURL,
                callbackId: callbackId
            )
            localChooserCoordinator = coordinator
            return coordinator.present(
                from: presenter,
                title: title.isEmpty ? L10n.string("lx_file_chooser_default_title") : title
            )
        }

        let coordinator = IOSDocumentPickerCoordinator(
            mode: .file(
                multiple: multiple,
                contentTypes: filterSpec.contentTypes
            ),
            callbackId: callbackId
        )
        pickerCoordinator = coordinator
        return coordinator.present(from: presenter, title: title, startIn: startIn)
    }

    @discardableResult
    static func chooseDirectory(
        title: String,
        startIn: String,
        callbackId: UInt64
    ) -> Bool {
        if SystemPickerGate.isOpen {
            let _ = onCallback(callbackId, false, SystemPickerGate.pickerOpenCode)
            return false
        }
        guard let presenter = LxApp.topViewController() else {
            let _ = onCallback(callbackId, false, "1000")
            return false
        }

        if let rootURL = resolveLocalChooserRoot(startIn) {
            let coordinator = IOSLocalFileChooserCoordinator(
                mode: .directory,
                rootURL: rootURL,
                callbackId: callbackId
            )
            localChooserCoordinator = coordinator
            return coordinator.present(
                from: presenter,
                title: title.isEmpty ? L10n.string("lx_file_chooser_default_title") : title
            )
        }

        let coordinator = IOSDocumentPickerCoordinator(
            mode: .directory,
            callbackId: callbackId
        )
        pickerCoordinator = coordinator
        return coordinator.present(from: presenter, title: title, startIn: startIn)
    }

    fileprivate static func clearPickerCoordinator(_ coordinator: IOSDocumentPickerCoordinator? = nil) {
        guard coordinator == nil || pickerCoordinator === coordinator else {
            return
        }
        pickerCoordinator = nil
    }

    fileprivate static func clearLocalChooserCoordinator(_ coordinator: IOSLocalFileChooserCoordinator? = nil) {
        guard coordinator == nil || localChooserCoordinator === coordinator else {
            return
        }
        localChooserCoordinator = nil
    }
}

private enum IOSDocumentPickerMode {
    case file(multiple: Bool, contentTypes: [UTType])
    case directory
}

private struct IOSLocalFileFilterSpec {
    let extensions: Set<String>
    let exactMimeTypes: Set<String>
    let wildcardMimeGroups: Set<String>
    let contentTypes: [UTType]
    let labels: [String]

    init(filtersJson: String) {
        let trimmed = filtersJson.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              let data = trimmed.data(using: .utf8),
              let values = try? JSONSerialization.jsonObject(with: data) as? [String] else {
            self.extensions = []
            self.exactMimeTypes = []
            self.wildcardMimeGroups = []
            self.contentTypes = allFileContentTypes()
            self.labels = []
            return
        }

        var extensions = Set<String>()
        var exactMimeTypes = Set<String>()
        var wildcardMimeGroups = Set<String>()
        var contentTypes: [UTType] = []
        var labels: [String] = []

        for rawValue in values {
            let value = rawValue.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !value.isEmpty else { continue }
            if value.contains("/") {
                let normalized = value.lowercased()
                if normalized.hasSuffix("/*") {
                    wildcardMimeGroups.insert(String(normalized.split(separator: "/").first ?? ""))
                } else {
                    exactMimeTypes.insert(normalized)
                }
                if let type = UTType(mimeType: value) {
                    contentTypes.append(type)
                }
                labels.append(Self.filterLabel(for: normalized))
            } else {
                let ext = value.trimmingCharacters(in: CharacterSet(charactersIn: ".")).lowercased()
                guard !ext.isEmpty else { continue }
                extensions.insert(ext)
                if let type = UTType(filenameExtension: ext) {
                    contentTypes.append(type)
                }
                labels.append(ext.uppercased())
            }
        }

        self.extensions = extensions
        self.exactMimeTypes = exactMimeTypes
        self.wildcardMimeGroups = wildcardMimeGroups
        self.contentTypes = contentTypes.isEmpty ? allFileContentTypes() : Array(Set(contentTypes))
        self.labels = Array(NSOrderedSet(array: labels)) as? [String] ?? labels
    }

    var isEmpty: Bool {
        extensions.isEmpty && exactMimeTypes.isEmpty && wildcardMimeGroups.isEmpty
    }

    func matches(fileURL: URL) -> Bool {
        guard !isEmpty else { return true }
        let ext = fileURL.pathExtension.lowercased()
        if !ext.isEmpty && extensions.contains(ext) {
            return true
        }
        guard !ext.isEmpty,
              let mimeType = UTType(filenameExtension: ext)?.preferredMIMEType?.lowercased() else {
            return false
        }
        if exactMimeTypes.contains(mimeType) {
            return true
        }
        let group = mimeType.split(separator: "/").first.map(String.init) ?? ""
        return !group.isEmpty && wildcardMimeGroups.contains(group)
    }

    private static func filterLabel(for value: String) -> String {
        switch value {
        case "image/*":
            return L10n.string("lx_file_chooser_filter_images")
        case "video/*":
            return L10n.string("lx_file_chooser_filter_videos")
        case "audio/*":
            return L10n.string("lx_file_chooser_filter_audio")
        default:
            return value.split(separator: "/").last.map(String.init)?.uppercased() ?? value.uppercased()
        }
    }
}

@MainActor
private final class IOSDocumentPickerCoordinator: NSObject, UIDocumentPickerDelegate {
    private let mode: IOSDocumentPickerMode
    private let callbackId: UInt64
    private weak var picker: UIDocumentPickerViewController?
    private var didFinish = false

    init(mode: IOSDocumentPickerMode, callbackId: UInt64) {
        self.mode = mode
        self.callbackId = callbackId
    }

    func present(from presenter: UIViewController, title: String, startIn: String) -> Bool {
        let controller: UIDocumentPickerViewController
        switch mode {
        case .file(let multiple, let contentTypes):
            controller = UIDocumentPickerViewController(
                forOpeningContentTypes: contentTypes.isEmpty ? allFileContentTypes() : contentTypes,
                asCopy: true
            )
            controller.allowsMultipleSelection = multiple
        case .directory:
            controller = UIDocumentPickerViewController(
                forOpeningContentTypes: [.folder],
                asCopy: false
            )
            controller.allowsMultipleSelection = false
        }

        controller.delegate = self
        controller.modalPresentationStyle = .formSheet
        applyStartIn(startIn, to: controller)
        picker = controller
        SystemPickerGate.present(controller, from: presenter, abandoned: { [weak self] in
            guard let self, !self.didFinish else { return }
            self.emitPayload(canceled: true, paths: [])
            self.finish()
        }) { [weak self] busy in
            guard let self else { return }
            let _ = onCallback(self.callbackId, false, busy ? SystemPickerGate.pickerOpenCode : "1000")
            self.finish()
        }
        let _ = title
        return true
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        emitPayload(canceled: true, paths: [])
        finish()
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard !didFinish else {
            return
        }

        let picked = urls
        if picked.isEmpty {
            let _ = onCallback(callbackId, false, "1000")
            finish()
            return
        }

        do {
            let selectedPaths = try picked.map { try registerPickedItem(from: $0) }
            emitPayload(canceled: false, paths: selectedPaths)
        } catch {
            let _ = onCallback(callbackId, false, "1000")
        }
        finish()
    }

    private func emitPayload(canceled: Bool, paths: [String]) {
        let payload: [String: Any] = [
            "canceled": canceled,
            "paths": paths,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: payload, options: []),
              let json = String(data: data, encoding: .utf8) else {
            let _ = onCallback(callbackId, false, "1000")
            return
        }
        let _ = onCallback(callbackId, true, json)
    }

    private func applyStartIn(_ startIn: String, to controller: UIDocumentPickerViewController) {
        let trimmed = startIn.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return
        }
        let candidate = URL(fileURLWithPath: trimmed)
        var isDirectory: ObjCBool = false
        if FileManager.default.fileExists(atPath: candidate.path, isDirectory: &isDirectory) {
            controller.directoryURL = isDirectory.boolValue
                ? candidate
                : candidate.deletingLastPathComponent()
        }
    }

    private func registerPickedItem(from sourceURL: URL) throws -> String {
        guard sourceURL.isFileURL else {
            throw NSError(domain: "LxAppFile", code: 1000, userInfo: nil)
        }

        // A directory's access must outlive this call; a file is a copy that
        // needs no access afterwards.
        var holdsDirectory = false
        if case .directory = mode {
            LxAppFile.holdDirectoryAccess(sourceURL)
            holdsDirectory = true
        }
        let accessed = holdsDirectory ? false : sourceURL.startAccessingSecurityScopedResource()
        defer {
            if accessed {
                sourceURL.stopAccessingSecurityScopedResource()
            }
        }
        var isDirectory: ObjCBool = false
        let exists = FileManager.default.fileExists(atPath: sourceURL.path, isDirectory: &isDirectory)
        guard exists else {
            throw NSError(domain: "LxAppFile", code: 1000, userInfo: nil)
        }

        LxAppFile.registerSecurityScopedURL(sourceURL)
        return sourceURL.path
    }

    private func sanitizedName(_ name: String, fallback: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            return fallback
        }
        let invalid = CharacterSet(charactersIn: "/:\\")
        let parts = trimmed.components(separatedBy: invalid).filter { !$0.isEmpty }
        let joined = parts.joined(separator: "-")
        return joined.isEmpty ? fallback : joined
    }

    private func finish() {
        guard !didFinish else {
            return
        }
        didFinish = true
        picker?.delegate = nil
        picker = nil
        LxAppFile.clearPickerCoordinator(self)
    }
}

private enum IOSLocalChooserMode {
    case file(filterSpec: IOSLocalFileFilterSpec)
    case directory
}

@MainActor
private final class IOSLocalFileChooserCoordinator: NSObject {
    private let mode: IOSLocalChooserMode
    private let rootURL: URL
    private let callbackId: UInt64
    private weak var navigationController: UINavigationController?
    private var didFinish = false

    init(mode: IOSLocalChooserMode, rootURL: URL, callbackId: UInt64) {
        self.mode = mode
        self.rootURL = rootURL
        self.callbackId = callbackId
    }

    func present(from presenter: UIViewController, title: String) -> Bool {
        let controller = IOSLocalFileChooserViewController(
            titleText: title,
            rootURL: rootURL,
            mode: mode,
            onCancel: { [weak self] in
                self?.emitPayload(canceled: true, paths: [])
                self?.finish()
            },
            onSelect: { [weak self] url in
                guard let self else { return }
                do {
                    let resolvedPath = try self.prepareSelectedPath(url)
                    self.emitPayload(canceled: false, paths: [resolvedPath])
                } catch {
                    let _ = onCallback(self.callbackId, false, "1000")
                }
                self.finish()
            }
        )
        let nav = UINavigationController(rootViewController: controller)
        nav.modalPresentationStyle = UIModalPresentationStyle.fullScreen
        navigationController = nav
        SystemPickerGate.present(nav, from: presenter, abandoned: { [weak self] in
            guard let self, !self.didFinish else { return }
            self.emitPayload(canceled: true, paths: [])
            self.finish()
        }) { [weak self] busy in
            guard let self else { return }
            let _ = onCallback(self.callbackId, false, busy ? SystemPickerGate.pickerOpenCode : "1000")
            self.finish()
        }
        return true
    }

    fileprivate func emitPayload(canceled: Bool, paths: [String]) {
        let payload: [String: Any] = [
            "canceled": canceled,
            "paths": paths,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: payload, options: []),
              let json = String(data: data, encoding: .utf8) else {
            let _ = onCallback(callbackId, false, "1000")
            return
        }
        let _ = onCallback(callbackId, true, json)
    }

    private func prepareSelectedPath(_ url: URL) throws -> String {
        switch mode {
        case .directory:
            return url.path
        case .file:
            return url.path
        }
    }

    fileprivate func finish() {
        guard !didFinish else { return }
        didFinish = true
        navigationController?.dismiss(animated: true)
        navigationController = nil
        LxAppFile.clearLocalChooserCoordinator(self)
    }
}

@MainActor
private final class IOSLocalFileChooserViewController: UITableViewController {
    private struct Entry {
        let url: URL
        let isDirectory: Bool
    }

    private let titleText: String
    private let rootURL: URL
    private let mode: IOSLocalChooserMode
    private let onCancel: () -> Void
    private let onSelect: (URL) -> Void
    private var currentURL: URL
    private var entries: [Entry] = []
    private var revealedDeletePath: String?

    init(
        titleText: String,
        rootURL: URL,
        mode: IOSLocalChooserMode,
        onCancel: @escaping () -> Void,
        onSelect: @escaping (URL) -> Void
    ) {
        self.titleText = titleText
        self.rootURL = rootURL
        self.mode = mode
        self.onCancel = onCancel
        self.onSelect = onSelect
        self.currentURL = rootURL
        super.init(style: .insetGrouped)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        title = titleText
        tableView.register(UITableViewCell.self, forCellReuseIdentifier: "entry")
        tableView.separatorInset = UIEdgeInsets(top: 0, left: 58, bottom: 0, right: 0)
        navigationItem.backButtonDisplayMode = .minimal
        if currentURL == rootURL {
            navigationItem.leftBarButtonItem = UIBarButtonItem(
                image: UIImage(systemName: "chevron.backward"),
                style: .plain,
                target: self,
                action: #selector(cancelTapped)
            )
        }
        if case .directory = mode {
            navigationItem.rightBarButtonItem = UIBarButtonItem(
                title: L10n.string("lx_common_done"),
                style: .done,
                target: self,
                action: #selector(confirmDirectory)
            )
        }
        applyFilterHeader()
        reloadEntries()
    }

    private func applyFilterHeader() {
        guard case .file(let filterSpec) = mode, !filterSpec.labels.isEmpty else {
            tableView.tableHeaderView = UIView(frame: CGRect(x: 0, y: 0, width: tableView.bounds.width, height: 8))
            return
        }

        let summary = filterSpec.labels.prefix(3).joined(separator: " · ")
        let extraCount = max(0, filterSpec.labels.count - 3)
        let summaryText = extraCount > 0 ? "\(summary) +\(extraCount)" : summary

        let width = max(tableView.bounds.width, view.bounds.width)
        let container = UIView(frame: CGRect(x: 0, y: 0, width: width, height: 52))
        container.backgroundColor = .clear

        let chipBackground = UIView(frame: CGRect(x: 16, y: 8, width: max(0, width - 32), height: 32))
        chipBackground.autoresizingMask = [.flexibleWidth]
        chipBackground.backgroundColor = UIColor.systemBlue.withAlphaComponent(0.08)
        chipBackground.layer.cornerRadius = 12

        let label = UILabel(frame: CGRect(x: 12, y: 0, width: max(0, chipBackground.bounds.width - 24), height: chipBackground.bounds.height))
        label.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        label.font = .systemFont(ofSize: 12, weight: .semibold)
        label.textColor = .systemBlue
        label.text = L10n.string("lx_file_chooser_filter_label", summaryText)

        chipBackground.addSubview(label)
        container.addSubview(chipBackground)
        tableView.tableHeaderView = container
    }

    private func reloadEntries() {
        let urls = (try? FileManager.default.contentsOfDirectory(
            at: currentURL,
            includingPropertiesForKeys: [.isDirectoryKey],
            options: [.skipsHiddenFiles]
        )) ?? []

        let sorted = urls.sorted { lhs, rhs in
            let lhsDir = (try? lhs.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
            let rhsDir = (try? rhs.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
            if lhsDir != rhsDir {
                return lhsDir && !rhsDir
            }
            return lhs.lastPathComponent.localizedCaseInsensitiveCompare(rhs.lastPathComponent) == .orderedAscending
        }

        entries = sorted.compactMap { url in
            let isDirectory = (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
            if !isDirectory, case .file(let filterSpec) = mode, !filterSpec.matches(fileURL: url) {
                return nil
            }
            return Entry(url: url, isDirectory: isDirectory)
        }
        updateEmptyState(allURLs: sorted)
        tableView.reloadData()
    }

    private func updateEmptyState(allURLs: [URL]) {
        guard entries.isEmpty else {
            tableView.backgroundView = nil
            tableView.separatorStyle = .singleLine
            return
        }

        let titleText: String
        let subtitleText: String
        switch mode {
        case .directory:
            titleText = L10n.string("lx_file_chooser_empty_title")
            subtitleText = L10n.string("lx_file_chooser_empty_subtitle")
        case .file(let filterSpec):
            let hasReadableFiles = allURLs.contains { url in
                ((try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false) == false
            }
            if !filterSpec.isEmpty && hasReadableFiles {
                titleText = L10n.string("lx_file_chooser_filtered_empty_title")
                subtitleText = L10n.string("lx_file_chooser_filtered_empty_subtitle")
            } else {
                titleText = L10n.string("lx_file_chooser_empty_title")
                subtitleText = L10n.string("lx_file_chooser_empty_subtitle")
            }
        }

        let container = UIView()
        let stack = UIStackView()
        stack.axis = .vertical
        stack.alignment = .center
        stack.spacing = 8
        stack.translatesAutoresizingMaskIntoConstraints = false

        let titleLabel = UILabel()
        titleLabel.text = titleText
        titleLabel.font = .boldSystemFont(ofSize: 20)
        titleLabel.textColor = .label
        titleLabel.textAlignment = .center
        titleLabel.numberOfLines = 0

        let subtitleLabel = UILabel()
        subtitleLabel.text = subtitleText
        subtitleLabel.font = .systemFont(ofSize: 14)
        subtitleLabel.textColor = .secondaryLabel
        subtitleLabel.textAlignment = .center
        subtitleLabel.numberOfLines = 0

        stack.addArrangedSubview(titleLabel)
        stack.addArrangedSubview(subtitleLabel)
        container.addSubview(stack)

        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: container.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: container.centerYAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: container.leadingAnchor, constant: 24),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: container.trailingAnchor, constant: -24),
        ])

        tableView.backgroundView = container
        tableView.separatorStyle = .none
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        entries.count
    }

    override func tableView(_ tableView: UITableView, cellForRowAt indexPath: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell(style: .subtitle, reuseIdentifier: "entry")
        let entry = entries[indexPath.row]
        var content = cell.defaultContentConfiguration()
        content.text = entry.url.lastPathComponent
        content.secondaryText = subtitle(for: entry)
        content.image = UIImage(systemName: entry.isDirectory ? "folder.fill" : "doc.fill")
        content.imageProperties.tintColor = entry.isDirectory ? .systemBlue : .secondaryLabel
        content.imageProperties.maximumSize = CGSize(width: 22, height: 22)
        content.textProperties.font = .systemFont(ofSize: 17, weight: .medium)
        content.secondaryTextProperties.color = .secondaryLabel
        cell.contentConfiguration = content
        cell.accessoryType = entry.isDirectory && revealedDeletePath != entry.url.path ? .disclosureIndicator : .none
        cell.selectionStyle = .default
        if revealedDeletePath == entry.url.path {
            let deleteButton = UIButton(type: .system)
            deleteButton.setTitle(L10n.string("lx_common_delete"), for: .normal)
            deleteButton.setTitleColor(.systemRed, for: .normal)
            deleteButton.titleLabel?.font = .boldSystemFont(ofSize: 14)
            deleteButton.frame = CGRect(x: 0, y: 0, width: 56, height: 28)
            deleteButton.addAction(UIAction { [weak self] _ in
                self?.deleteEntry(entry)
            }, for: .touchUpInside)
            cell.accessoryView = deleteButton
        } else {
            cell.accessoryView = nil
        }
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt indexPath: IndexPath) {
        tableView.deselectRow(at: indexPath, animated: true)
        if revealedDeletePath != nil {
            return
        }
        let entry = entries[indexPath.row]
        if entry.isDirectory {
            let next = IOSLocalFileChooserViewController(
                titleText: titleText,
                rootURL: rootURL,
                mode: mode,
                onCancel: onCancel,
                onSelect: onSelect
            )
            next.currentURL = entry.url
            navigationController?.pushViewController(next, animated: true)
            return
        }

        if case .file = mode {
            onSelect(entry.url)
        }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        if tableView.gestureRecognizers?.contains(where: { $0 is UILongPressGestureRecognizer }) != true {
            let recognizer = UILongPressGestureRecognizer(target: self, action: #selector(handleLongPress(_:)))
            recognizer.minimumPressDuration = 0.5
            tableView.addGestureRecognizer(recognizer)
        }
    }

    @objc
    private func cancelTapped() {
        if revealedDeletePath != nil {
            revealedDeletePath = nil
            tableView.reloadData()
            return
        }
        onCancel()
    }

    @objc
    private func confirmDirectory() {
        onSelect(currentURL)
    }

    private func deleteEntry(_ entry: Entry) {
        do {
            guard entry.url.path.hasPrefix(rootURL.path) else {
                return
            }
            try FileManager.default.removeItem(at: entry.url)
            revealedDeletePath = nil
            reloadEntries()
        } catch {
            revealedDeletePath = nil
            reloadEntries()
        }
    }

    @objc
    private func handleLongPress(_ recognizer: UILongPressGestureRecognizer) {
        guard recognizer.state == .began else { return }
        let location = recognizer.location(in: tableView)
        guard let indexPath = tableView.indexPathForRow(at: location) else { return }
        let entry = entries[indexPath.row]
        revealedDeletePath = entry.url.path
        tableView.reloadData()
    }

    private func subtitle(for entry: Entry) -> String {
        if entry.isDirectory {
            return L10n.string("lx_file_chooser_folder_subtitle")
        }

        let attributes = try? FileManager.default.attributesOfItem(atPath: entry.url.path)
        let fileSize = (attributes?[.size] as? NSNumber)?.int64Value ?? 0
        let date = attributes?[.modificationDate] as? Date
        let sizeText = ByteCountFormatter.string(fromByteCount: fileSize, countStyle: .file)
        if let date {
            let relative = RelativeDateTimeFormatter().localizedString(for: date, relativeTo: Date())
            return "\(sizeText) · \(relative)"
        }
        return sizeText
    }
}

private func parseDocumentContentTypes(_ filtersJson: String) -> [UTType] {
    guard !filtersJson.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
          let data = filtersJson.data(using: .utf8),
          let values = try? JSONSerialization.jsonObject(with: data) as? [String] else {
        return allFileContentTypes()
    }

    let contentTypes = values.compactMap { raw -> UTType? in
        let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty else {
            return nil
        }
        if value.contains("/") {
            return UTType(mimeType: value)
        }
        let ext = value.trimmingCharacters(in: CharacterSet(charactersIn: "."))
        return ext.isEmpty ? nil : UTType(filenameExtension: ext)
    }

    return contentTypes.isEmpty ? allFileContentTypes() : Array(Set(contentTypes))
}

private func resolveLocalChooserRoot(_ startIn: String) -> URL? {
    let trimmed = startIn.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !trimmed.isEmpty else {
        return nil
    }

    let candidate = URL(fileURLWithPath: trimmed)
    var isDirectory: ObjCBool = false
    guard FileManager.default.fileExists(atPath: candidate.path, isDirectory: &isDirectory) else {
        return nil
    }
    return isDirectory.boolValue ? candidate : candidate.deletingLastPathComponent()
}

private func emitFileHandleJson(_ callbackId: UInt64, _ payload: [String: Any]) {
    if let data = try? JSONSerialization.data(withJSONObject: payload, options: []),
       let json = String(data: data, encoding: .utf8) {
        let _ = onCallback(callbackId, true, json)
    } else {
        let _ = onCallback(callbackId, false, "1000")
    }
}

private func emitFileHandleError(_ callbackId: UInt64, code: String, reason: String?, message: String) {
    var err: [String: Any] = ["code": code, "message": message]
    if let reason {
        err["reason"] = reason
    }
    emitFileHandleJson(callbackId, ["error": err])
}

private enum GrantResolution {
    /// `stale`: the bookmark still resolves but must be re-minted while access is held.
    case resolved(URL, isBookmark: Bool, stale: Bool)
    case missing
    case revoked
}

private func resolveBookmarkGrant(_ grant: String) -> GrantResolution {
    guard grant.hasPrefix("bookmark:") else {
        return .resolved(URL(fileURLWithPath: grant), isBookmark: false, stale: false)
    }
    let b64 = String(grant.dropFirst("bookmark:".count))
    guard let data = Data(base64Encoded: b64) else { return .revoked }
    var stale = false
    do {
        let url = try URL(resolvingBookmarkData: data, options: [], relativeTo: nil, bookmarkDataIsStale: &stale)
        // Deleting in Files moves the item to Recently Deleted, where the bookmark still resolves.
        if url.pathComponents.contains(".Trash") {
            return .missing
        }
        return .resolved(url, isBookmark: true, stale: stale)
    } catch let err as NSError {
        if err.domain == NSCocoaErrorDomain,
           err.code == NSFileNoSuchFileError || err.code == NSFileReadNoSuchFileError {
            return .missing
        }
        // A removed File Provider item fails as noSuchItem; a revoked grant fails as no permission.
        if err.domain == NSFileProviderErrorDomain, err.code == NSFileProviderError.noSuchItem.rawValue {
            return .missing
        }
        return .revoked
    }
}

private func notFoundError() -> NSError {
    NSError(domain: NSCocoaErrorDomain, code: NSFileNoSuchFileError, userInfo: [NSLocalizedDescriptionKey: "file not found"])
}

private func makeBookmarkGrant(for url: URL) throws -> String {
    let data = try url.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil)
    return "bookmark:" + data.base64EncodedString()
}

/// Names the file across picks, which each mint new bookmark bytes: its document identifier,
/// kept across renames, on its volume's UUID (identifiers count per volume, and two drives can
/// mount under one name), else its path.
private func fileIdentity(for url: URL) -> String {
    var url = url
    url.removeAllCachedResourceValues()
    let values = try? url.resourceValues(forKeys: [.documentIdentifierKey, .volumeUUIDStringKey])
    if let document = values?.documentIdentifier, let volume = values?.volumeUUIDString {
        return "doc:\(volume):\(document)"
    }
    return "path:" + url.standardizedFileURL.resolvingSymlinksInPath().path
}

private func buildIOSStamp(for url: URL) throws -> [String: Any] {
    let keys: Set<URLResourceKey> = [.nameKey, .fileSizeKey, .contentModificationDateKey, .isWritableKey, .localizedNameKey]
    // URL caches resource values; a stale cache would hide a concurrent change.
    var url = url
    url.removeAllCachedResourceValues()
    let values = try url.resourceValues(forKeys: keys)
    var stamp: [String: Any] = [
        "name": values.name ?? url.lastPathComponent,
        "size": values.fileSize ?? 0,
        "writable": values.isWritable ?? true,
    ]
    if let date = values.contentModificationDate {
        let ns = Int64(date.timeIntervalSince1970 * 1_000_000_000.0)
        stamp["modifiedNs"] = String(ns)
    }
    let parent = url.deletingLastPathComponent().lastPathComponent
    if !parent.isEmpty {
        stamp["location"] = parent
    }
    return stamp
}

private func classifyIOSError(_ error: NSError) -> (String, String?) {
    if error.domain == NSCocoaErrorDomain {
        switch error.code {
        case NSFileReadNoSuchFileError, NSFileNoSuchFileError:
            return ("E_NOT_FOUND", nil)
        case NSFileReadNoPermissionError:
            return ("E_PERMISSION_DENIED", "accessRevoked")
        case NSFileWriteNoPermissionError:
            return ("E_PERMISSION_DENIED", "fileReadOnly")
        case NSFileWriteOutOfSpaceError:
            return ("E_IO", "storageFull")
        default:
            break
        }
    }
    return ("E_IO", nil)
}

/// Two attempts: "changed mid-read twice in a row" is the contract's failure.
private let fileHandleReadAttempts = 2

private func sameVersion(_ a: [String: Any], _ b: [String: Any]) -> Bool {
    (a["size"] as? Int) == (b["size"] as? Int) && (a["modifiedNs"] as? String) == (b["modifiedNs"] as? String)
}

private func handleFileHandleIO(
    callbackId: UInt64,
    op: String,
    grant: String,
    destPath: String,
    srcPath: String,
    maxBytes: UInt64
) {
    let url: URL
    let isBookmark: Bool
    let isStale: Bool
    switch resolveBookmarkGrant(grant) {
    case .missing:
        emitFileHandleError(callbackId, code: "E_NOT_FOUND", reason: nil, message: "file not found")
        return
    case .revoked:
        emitFileHandleError(callbackId, code: "E_PERMISSION_DENIED", reason: "accessRevoked", message: "access to the file was revoked")
        return
    case .resolved(let resolved, let bookmark, let stale):
        url = resolved
        isBookmark = bookmark
        isStale = stale
    }
    let accessed = url.startAccessingSecurityScopedResource()
    defer {
        if accessed {
            url.stopAccessingSecurityScopedResource()
        }
    }
    if !FileManager.default.fileExists(atPath: url.path) {
        // Without granted access the sandbox hides an existing file, so absence proves nothing.
        if accessed || !isBookmark {
            emitFileHandleError(callbackId, code: "E_NOT_FOUND", reason: nil, message: "file not found")
        } else {
            emitFileHandleError(callbackId, code: "E_PERMISSION_DENIED", reason: "accessRevoked", message: "access to the file was revoked")
        }
        return
    }
    // The core stores the re-minted grant in place of the stale one.
    var refreshedGrant: String?
    if isStale && accessed {
        refreshedGrant = try? makeBookmarkGrant(for: url)
    }

    let coordinator = NSFileCoordinator(filePresenter: nil)
    var coordError: NSError?
    var innerError: NSError?
    var resultStamp: [String: Any]?
    var tooLarge = false
    var torn = false

    switch op {
    case "stat":
        coordinator.coordinate(readingItemAt: url, options: [], error: &coordError) { readURL in
            do {
                resultStamp = try buildIOSStamp(for: readURL)
            } catch let err as NSError {
                innerError = err
            }
        }
    case "read":
        coordinator.coordinate(readingItemAt: url, options: [], error: &coordError) { readURL in
            do {
                // A writer outside file coordination can still change the file mid-read.
                for _ in 0..<fileHandleReadAttempts {
                    let before = try buildIOSStamp(for: readURL)
                    let size = (before["size"] as? Int) ?? 0
                    if UInt64(max(size, 0)) > maxBytes {
                        tooLarge = true
                        return
                    }
                    let data = try Data(contentsOf: readURL)
                    if UInt64(data.count) > maxBytes {
                        tooLarge = true
                        return
                    }
                    let after = try buildIOSStamp(for: readURL)
                    if sameVersion(before, after), data.count == (after["size"] as? Int) {
                        try data.write(to: URL(fileURLWithPath: destPath), options: .atomic)
                        resultStamp = after
                        return
                    }
                }
                torn = true
            } catch let err as NSError {
                innerError = err
            }
        }
    case "replace":
        coordinator.coordinate(writingItemAt: url, options: .forReplacing, error: &coordError) { writeURL in
            do {
                guard FileManager.default.fileExists(atPath: writeURL.path) else {
                    innerError = notFoundError()
                    return
                }
                let data = try Data(contentsOf: URL(fileURLWithPath: srcPath))
                try data.write(to: writeURL, options: .atomic)
                resultStamp = try buildIOSStamp(for: writeURL)
            } catch let err as NSError {
                innerError = err
            }
        }
    default:
        emitFileHandleError(callbackId, code: "E_NOT_SUPPORTED", reason: nil, message: "unknown op")
        return
    }

    if tooLarge {
        emitFileHandleError(callbackId, code: "E_QUOTA", reason: "fileTooLarge", message: "file exceeds \(maxBytes) byte limit")
        return
    }
    if torn {
        emitFileHandleError(callbackId, code: "E_IO", reason: nil, message: "file changed while reading twice in a row")
        return
    }
    if let err = innerError ?? coordError {
        let (code, reason) = classifyIOSError(err)
        // A localized description can name the file: only fixed text leaves here.
        emitFileHandleError(callbackId, code: code, reason: reason, message: "file operation failed")
        return
    }
    if let stamp = resultStamp {
        var reply: [String: Any] = ["stamp": stamp]
        if let refreshedGrant {
            reply["grant"] = refreshedGrant
        }
        emitFileHandleJson(callbackId, reply)
    } else {
        emitFileHandleError(callbackId, code: "E_IO", reason: nil, message: "missing file stamp")
    }
}

@MainActor
private final class IOSFileHandlePickerCoordinator: NSObject, UIDocumentPickerDelegate {
    enum Mode {
        case open(contentTypes: [UTType], startIn: String)
        case save(suggestedName: String, payloadPath: String, startIn: String)
    }

    private let mode: Mode
    private let callbackId: UInt64
    private var stagedTempURL: URL?
    private var didFinish = false

    init(mode: Mode, callbackId: UInt64) {
        self.mode = mode
        self.callbackId = callbackId
    }

    func present(from presenter: UIViewController) -> Bool {
        let controller: UIDocumentPickerViewController
        let startIn: String
        switch mode {
        case .open(let contentTypes, let start):
            startIn = start
            controller = UIDocumentPickerViewController(
                forOpeningContentTypes: contentTypes.isEmpty ? allFileContentTypes() : contentTypes,
                asCopy: false
            )
            controller.allowsMultipleSelection = false
        case .save(let suggestedName, let payloadPath, let start):
            startIn = start
            let tempDir = FileManager.default.temporaryDirectory.appendingPathComponent("lx-save-stage-\(UUID().uuidString)", isDirectory: true)
            let safeName = suggestedName.isEmpty ? "untitled" : suggestedName
            let stagedURL = tempDir.appendingPathComponent(safeName)
            do {
                try FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
                if !payloadPath.isEmpty {
                    try FileManager.default.copyItem(at: URL(fileURLWithPath: payloadPath), to: stagedURL)
                } else {
                    try Data().write(to: stagedURL)
                }
                stagedTempURL = tempDir
            } catch {
                emitFileHandleError(callbackId, code: "E_IO", reason: nil, message: "stage save payload failed")
                finish()
                return true
            }
            controller = UIDocumentPickerViewController(forExporting: [stagedURL], asCopy: false)
        }

        if !startIn.isEmpty, case .resolved(let startURL, let isBookmark, _) = resolveBookmarkGrant(startIn) {
            // A bookmark is always a file handle; checking it on disk would need its scoped access.
            if isBookmark {
                controller.directoryURL = startURL.deletingLastPathComponent()
            } else {
                var isDir: ObjCBool = false
                if FileManager.default.fileExists(atPath: startURL.path, isDirectory: &isDir) {
                    controller.directoryURL = isDir.boolValue ? startURL : startURL.deletingLastPathComponent()
                }
            }
        }
        controller.delegate = self
        controller.modalPresentationStyle = .formSheet
        SystemPickerGate.present(controller, from: presenter, abandoned: { [weak self] in
            guard let self, !self.didFinish else { return }
            emitFileHandleJson(self.callbackId, ["canceled": true])
            self.finish()
        }) { [weak self] busy in
            guard let self, !self.didFinish else { return }
            if busy {
                emitFileHandleError(self.callbackId, code: "E_INVALID_STATE", reason: "pickerOpen", message: "a system picker is already open")
            } else {
                emitFileHandleError(self.callbackId, code: "E_IO", reason: nil, message: "no presenter")
            }
            self.finish()
        }
        return true
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        guard !didFinish else { return }
        emitFileHandleJson(callbackId, ["canceled": true])
        finish()
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard !didFinish else { return }
        guard let url = urls.first else {
            emitFileHandleJson(callbackId, ["canceled": true])
            finish()
            return
        }
        let accessed = url.startAccessingSecurityScopedResource()
        defer {
            if accessed {
                url.stopAccessingSecurityScopedResource()
            }
        }
        do {
            let grant = try makeBookmarkGrant(for: url)
            let identity = fileIdentity(for: url)
            let name = url.lastPathComponent
            let mimeType = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType
            switch mode {
            case .open:
                var payload: [String: Any] = [
                    "canceled": false,
                    "grant": grant,
                    "identity": identity,
                    "name": name,
                ]
                if let mimeType { payload["mimeType"] = mimeType }
                emitFileHandleJson(callbackId, payload)
            case .save:
                let stamp = try buildIOSStamp(for: url)
                var payload: [String: Any] = [
                    "canceled": false,
                    "grant": grant,
                    "identity": identity,
                    "name": name,
                    "stamp": stamp,
                ]
                if let mimeType { payload["mimeType"] = mimeType }
                emitFileHandleJson(callbackId, payload)
            }
        } catch let err as NSError {
            let (code, reason) = classifyIOSError(err)
            emitFileHandleError(callbackId, code: code, reason: reason, message: "save failed")
        }
        finish()
    }

    private func finish() {
        didFinish = true
        if let tempDir = stagedTempURL {
            try? FileManager.default.removeItem(at: tempDir)
            stagedTempURL = nil
        }
        LxAppFile.clearFileHandleCoordinator(self)
    }
}

@MainActor
private final class IOSDocumentPreviewCoordinator: NSObject, QLPreviewControllerDataSource, @preconcurrency QLPreviewControllerDelegate {
    private let fileURL: URL
    private let showMenu: Bool
    private weak var previewController: QLPreviewController?

    init(fileURL: URL, showMenu: Bool) {
        self.fileURL = fileURL
        self.showMenu = showMenu
    }

    func present(from presenter: UIViewController) -> Bool {
        let controller = QLPreviewController()
        controller.dataSource = self
        controller.delegate = self

        if !showMenu {
            controller.navigationItem.rightBarButtonItem = nil
        }

        controller.navigationItem.leftBarButtonItem = nil
        controller.navigationItem.rightBarButtonItem = UIBarButtonItem(
            barButtonSystemItem: .close,
            target: self,
            action: #selector(dismissPreview)
        )

        let navigationController = UINavigationController(rootViewController: controller)
        navigationController.modalPresentationStyle = .fullScreen
        if #available(iOS 13.0, *) {
            navigationController.isModalInPresentation = true
        }

        previewController = controller
        presenter.present(navigationController, animated: true)
        return true
    }

    func numberOfPreviewItems(in controller: QLPreviewController) -> Int {
        1
    }

    func previewController(_ controller: QLPreviewController, previewItemAt index: Int) -> QLPreviewItem {
        fileURL as NSURL
    }

    @available(iOS 13.0, *)
    func previewController(
        _ controller: QLPreviewController,
        editingModeFor previewItem: QLPreviewItem
    ) -> QLPreviewItemEditingMode {
        .disabled
    }

    func previewControllerDidDismiss(_ controller: QLPreviewController) {
        if LxAppFile.previewCoordinator === self {
            LxAppFile.previewCoordinator = nil
        }
    }

    @objc
    private func dismissPreview() {
        if let nav = previewController?.navigationController {
            nav.dismiss(animated: true)
        } else {
            previewController?.dismiss(animated: true)
        }
    }
}
#elseif os(macOS)
import AppKit
import Foundation
import Quartz
import UniformTypeIdentifiers
import CLingXiaRustAPI

@MainActor
enum LxAppFile {
    static var qlController: MacDocumentQuickLookController?

    static func clearQLController(_ controller: MacDocumentQuickLookController? = nil) {
        guard controller == nil || qlController === controller else {
            return
        }
        qlController = nil
    }

    static func closeQLController() {
        qlController?.finish(shouldClosePanel: true)
    }

    static func withSecurityScopedAccess<T>(path: String, _ body: () -> T) -> T {
        let _ = path
        return body()
    }

    @discardableResult
    static func reviewDocument(path: String, mimeType: String?, showMenu: Bool = true) -> Bool {
        let fileURL = URL(fileURLWithPath: path)
        guard FileManager.default.fileExists(atPath: fileURL.path) else {
            return false
        }

        let _ = (mimeType, showMenu)
        closeQLController()

        let controller = MacDocumentQuickLookController(fileURL: fileURL)
        // The shell checks this reference when Quick Look asks for panel control.
        qlController = controller
        guard controller.show() else {
            clearQLController(controller)
            return false
        }
        return true
    }

    @discardableResult
    static func openExternal(path: String, mimeType: String?, showMenu: Bool = true) -> Bool {
        let fileURL = URL(fileURLWithPath: path)
        guard FileManager.default.fileExists(atPath: fileURL.path) else {
            return false
        }

        let _ = (mimeType, showMenu)
        return NSWorkspace.shared.open(fileURL)
    }

    @discardableResult
    static func fileHandleCall(
        callbackId: UInt64,
        op: String,
        argsJson: String
    ) -> Bool {
        let _ = (callbackId, op, argsJson)
        return false
    }

    @discardableResult
    static func chooseFile(
        title: String,
        startIn: String,
        multiple: Bool,
        filtersJson: String,
        callbackId: UInt64
    ) -> Bool {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = multiple
        panel.resolvesAliases = true
        if !title.isEmpty {
            panel.title = title
        }
        applyStartIn(startIn, to: panel)
        let contentTypes = parseDocumentContentTypesForMac(filtersJson)
        if !contentTypes.isEmpty, !(contentTypes.count == 1 && contentTypes.first == .item) {
            panel.allowedContentTypes = contentTypes
        }

        guard panel.runModal() == .OK else {
            let _ = onCallback(callbackId, true, "{\"canceled\":true,\"paths\":[]}")
            return true
        }

        let paths = panel.urls.map(\.path)
        guard !paths.isEmpty else {
            let _ = onCallback(callbackId, false, "1000")
            return false
        }
        guard let data = try? JSONSerialization.data(withJSONObject: [
            "canceled": false,
            "paths": paths,
        ]),
        let json = String(data: data, encoding: .utf8) else {
            let _ = onCallback(callbackId, false, "1000")
            return false
        }
        let _ = onCallback(callbackId, true, json)
        return true
    }

    @discardableResult
    static func chooseDirectory(
        title: String,
        startIn: String,
        callbackId: UInt64
    ) -> Bool {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        panel.resolvesAliases = true
        if !title.isEmpty {
            panel.title = title
        }
        applyStartIn(startIn, to: panel)

        guard panel.runModal() == .OK else {
            let _ = onCallback(callbackId, true, "{\"canceled\":true,\"paths\":[]}")
            return true
        }

        let paths = panel.urls.map(\.path)
        guard !paths.isEmpty else {
            let _ = onCallback(callbackId, false, "1000")
            return false
        }
        guard let data = try? JSONSerialization.data(withJSONObject: [
            "canceled": false,
            "paths": paths,
        ]),
        let json = String(data: data, encoding: .utf8) else {
            let _ = onCallback(callbackId, false, "1000")
            return false
        }
        let _ = onCallback(callbackId, true, json)
        return true
    }

    private static func applyStartIn(_ startIn: String, to panel: NSOpenPanel) {
        let trimmed = startIn.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return
        }
        let candidate = URL(fileURLWithPath: trimmed)
        var isDirectory: ObjCBool = false
        if FileManager.default.fileExists(atPath: candidate.path, isDirectory: &isDirectory) {
            panel.directoryURL = isDirectory.boolValue ? candidate : candidate.deletingLastPathComponent()
        }
    }

    private static func parseDocumentContentTypesForMac(_ filtersJson: String) -> [UTType] {
        guard !filtersJson.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              let data = filtersJson.data(using: .utf8),
              let values = try? JSONSerialization.jsonObject(with: data) as? [String] else {
            return [.item]
        }

        let contentTypes = values.compactMap { raw -> UTType? in
            let value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !value.isEmpty else { return nil }
            if value.contains("/") {
                return UTType(mimeType: value)
            }
            let ext = value.trimmingCharacters(in: CharacterSet(charactersIn: "."))
            return ext.isEmpty ? nil : UTType(filenameExtension: ext)
        }

        return contentTypes.isEmpty ? [.item] : Array(Set(contentTypes))
    }
}

@MainActor
final class MacDocumentQuickLookController: NSObject, @preconcurrency QLPreviewPanelDataSource, @preconcurrency QLPreviewPanelDelegate {
    private let item: QLPreviewURL
    private var closeObserver: NSObjectProtocol?
    private var didFinish = false

    init(fileURL: URL) {
        self.item = QLPreviewURL(url: fileURL)
        super.init()
    }

    func show() -> Bool {
        guard let panel = QLPreviewPanel.shared() else {
            return false
        }
        installCloseObserver(for: panel)
        panel.updateController()
        panel.makeKeyAndOrderFront(nil)
        // A host without LxAppShell may manage the panel through its own responder.
        if panel.dataSource !== self {
            attach(to: panel)
        }
        return true
    }

    func attach(to panel: QLPreviewPanel) {
        panel.dataSource = self
        panel.delegate = self
        panel.reloadData()
        panel.currentPreviewItemIndex = 0
    }

    func finish(shouldClosePanel: Bool) {
        guard !didFinish else {
            return
        }
        didFinish = true

        let panel = QLPreviewPanel.shared()
        removeCloseObserver()
        panel?.delegate = nil
        panel?.dataSource = nil
        LxAppFile.clearQLController(self)

        if shouldClosePanel {
            panel?.orderOut(nil)
        }
    }

    private func installCloseObserver(for panel: QLPreviewPanel) {
        removeCloseObserver()
        closeObserver = NotificationCenter.default.addObserver(
            forName: NSWindow.willCloseNotification,
            object: panel,
            queue: nil
        ) { [weak self] _ in
            DispatchQueue.main.async {
                self?.finish(shouldClosePanel: false)
            }
        }
    }

    private func removeCloseObserver() {
        guard let closeObserver else {
            return
        }
        NotificationCenter.default.removeObserver(closeObserver)
        self.closeObserver = nil
    }

    func numberOfPreviewItems(in panel: QLPreviewPanel!) -> Int {
        1
    }

    func previewPanel(_ panel: QLPreviewPanel!, previewItemAt index: Int) -> (any QLPreviewItem)! {
        item
    }

    func previewPanel(_ panel: QLPreviewPanel!, handle event: NSEvent!) -> Bool {
        false
    }
}

private final class QLPreviewURL: NSObject, QLPreviewItem {
    let previewItemURL: URL?
    let previewItemTitle: String?

    init(url: URL) {
        self.previewItemURL = url
        self.previewItemTitle = url.lastPathComponent
        super.init()
    }
}
#endif
