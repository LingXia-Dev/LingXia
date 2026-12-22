import Foundation
import CLingXiaRustAPI

#if os(iOS)
import UIKit
#elseif os(macOS)
import AppKit
#endif

enum LxAppShare {
    #if os(macOS)
    @MainActor
    private static var macShareCoordinators: [UInt64: MacShareCoordinator] = [:]

    @MainActor
    private final class MacShareCoordinator: NSObject, @preconcurrency NSSharingServicePickerDelegate, @preconcurrency NSSharingServiceDelegate {
        let callbackId: UInt64
        var picker: NSSharingServicePicker?
        private var finished = false

        init(callbackId: UInt64) {
            self.callbackId = callbackId
        }

        func sharingServicePicker(
            _ sharingServicePicker: NSSharingServicePicker,
            delegateFor sharingService: NSSharingService
        ) -> (any NSSharingServiceDelegate)? {
            self
        }

        func sharingServicePicker(
            _ sharingServicePicker: NSSharingServicePicker,
            didChoose service: NSSharingService?
        ) {
            guard service != nil else {
                finish(success: true, payload: "{\"completed\":false}")
                return
            }
        }

        func sharingService(_ sharingService: NSSharingService, didShareItems items: [Any]) {
            finish(success: true, payload: "{\"completed\":true}")
        }

        func sharingService(
            _ sharingService: NSSharingService,
            didFailToShareItems items: [Any],
            error: any Error
        ) {
            LXLog.error("macOS sharing service failed", category: "Share", error: error)
            finish(success: false, payload: "1000")
        }

        private func finish(success: Bool, payload: String) {
            guard !finished else { return }
            finished = true
            picker = nil
            LxAppShare.macShareCoordinators.removeValue(forKey: callbackId)
            _ = onCallback(callbackId, success, payload)
        }
    }
    #endif

    @discardableResult
    @MainActor
    static func share(
        title: String,
        text: String,
        url: String,
        filesJson: String,
        callbackId: UInt64
    ) -> Bool {
        let files: [String]
        do {
            let data = Data(filesJson.utf8)
            files = try JSONDecoder().decode([String].self, from: data)
        } catch {
            let _ = onCallback(callbackId, false, "1002")
            return false
        }

        var items: [Any] = []
        let trimmedTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let trimmedText = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let trimmedURL = url.trimmingCharacters(in: .whitespacesAndNewlines)
        let shareURL = URL(string: trimmedURL).flatMap { parsedURL in
            parsedURL.scheme == nil ? nil : parsedURL
        }
        let hasFiles = !files.isEmpty
        #if os(iOS)
        let shouldShareText = !hasFiles && shareURL == nil
        #else
        let shouldShareText = !hasFiles
        #endif
        if shouldShareText, let shareText = combinedText(title: trimmedTitle, text: trimmedText) {
            #if os(iOS)
            items.append(shareText as NSString)
            #else
            items.append(shareText)
            #endif
        }
        if let shareURL {
            items.append(shareURL)
        }
        for path in files {
            let parsedURL = URL(string: path)
            let fileURL: URL
            if let parsedURL, parsedURL.isFileURL {
                fileURL = parsedURL
            } else {
                fileURL = URL(fileURLWithPath: path)
            }
            let isReadableFile = LxAppFile.withSecurityScopedAccess(path: fileURL.path) {
                var isDirectory: ObjCBool = false
                let exists = FileManager.default.fileExists(atPath: fileURL.path, isDirectory: &isDirectory)
                return exists && !isDirectory.boolValue
            }
            guard isReadableFile else {
                let _ = onCallback(callbackId, false, "1000")
                return false
            }
            items.append(fileURL)
        }

        guard !items.isEmpty else {
            let _ = onCallback(callbackId, false, "1002")
            return false
        }

        #if os(iOS)
        return shareIOS(items: items, callbackId: callbackId)
        #elseif os(macOS)
        return shareMacOS(items: items, callbackId: callbackId)
        #else
        let _ = onCallback(callbackId, false, "1000")
        return false
        #endif
    }

    #if os(iOS)
    @MainActor
    private static func shareIOS(items: [Any], callbackId: UInt64) -> Bool {
        guard let presenter = LxApp.topViewController() else {
            let _ = onCallback(callbackId, false, "1000")
            return false
        }
        let controller = UIActivityViewController(activityItems: items, applicationActivities: nil)
        controller.completionWithItemsHandler = { _, completed, _, error in
            if error != nil {
                let _ = onCallback(callbackId, false, "1000")
                return
            }
            let json = completed ? "{\"completed\":true}" : "{\"completed\":false}"
            let _ = onCallback(callbackId, true, json)
        }
        SystemPickerGate.present(controller, from: presenter, configure: { target in
            guard let popover = controller.popoverPresentationController else { return }
            popover.sourceView = target.view
            popover.sourceRect = CGRect(
                x: target.view.bounds.midX,
                y: target.view.bounds.midY,
                width: 1,
                height: 1
            )
            popover.permittedArrowDirections = []
        }, abandoned: {
            let _ = onCallback(callbackId, true, "{\"completed\":false}")
        }) { busy in
            let _ = onCallback(callbackId, false, busy ? SystemPickerGate.pickerOpenCode : "1000")
        }
        return true
    }
    #endif

    #if os(macOS)
    @MainActor
    private static func shareMacOS(items: [Any], callbackId: UInt64) -> Bool {
        guard let contentView = NSApp.keyWindow?.contentView ?? NSApp.mainWindow?.contentView else {
            let _ = onCallback(callbackId, false, "1000")
            return false
        }
        let picker = NSSharingServicePicker(items: items)
        let rect = NSRect(
            x: contentView.bounds.midX,
            y: contentView.bounds.midY,
            width: 1,
            height: 1
        )
        let coordinator = MacShareCoordinator(callbackId: callbackId)
        coordinator.picker = picker
        picker.delegate = coordinator
        macShareCoordinators[callbackId] = coordinator
        picker.show(relativeTo: rect, of: contentView, preferredEdge: .minY)
        return true
    }
    #endif

    private static func combinedText(title: String, text: String) -> String? {
        switch (title.isEmpty, text.isEmpty) {
        case (true, true):
            return nil
        case (false, true):
            return title
        case (true, false):
            return text
        case (false, false):
            return "\(title)\n\(text)"
        }
    }
}
