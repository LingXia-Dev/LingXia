#if os(macOS)
import AppKit
import UniformTypeIdentifiers
import CLingXiaSwiftAPI
import CLingXiaRustAPI

/// Runs a modal panel from the run loop. Begun inside a main-queue block it would hold back the
/// whole main queue, and with it every page and window, until it closes.
@MainActor
func outsideMainQueue(_ work: @escaping @MainActor () -> Void) {
    RunLoop.main.perform(inModes: [.common]) { MainActor.assumeIsolated(work) }
}

extension LxAppMedia {
    nonisolated static func chooseMedia(
        max_count: UInt32,
        mode: RustStr,
        source_types_json: RustStr,
        camera_facing: RustStr,
        max_duration: UInt32?,
        callback_id: UInt64
    ) -> Bool {
        let modeStr = mode.toString().lowercased()
        let _ = (source_types_json, camera_facing, max_duration)

        DispatchQueue.main.async {
            let selectionLimit = max(1, Int(max_count))
            presentOpenPanel(
                mode: modeStr,
                selectionLimit: selectionLimit,
                callbackId: callback_id
            )
        }

        return true
    }

    nonisolated private static func sendDone(_ callbackId: UInt64) {
        let _ = onCallback(callbackId, true, "{\"done\":true}")
    }

    @MainActor
    private static func presentOpenPanel(mode: String, selectionLimit: Int, callbackId: UInt64) {
        let panel = NSOpenPanel()
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = selectionLimit > 1
        panel.resolvesAliases = true
        panel.title = "Choose Media"
        panel.prompt = "Choose"

        configureOpenPanelTypes(panel, mode: mode)

        outsideMainQueue {
            answerMedia(
                of: panel, response: panel.runModal(), mode: mode, selectionLimit: selectionLimit, callbackId: callbackId)
        }
    }

    @MainActor
    private static func answerMedia(
        of panel: NSOpenPanel, response: NSApplication.ModalResponse, mode: String, selectionLimit: Int, callbackId: UInt64
    ) {
        guard response == .OK else {
            let _ = onCallback(callbackId, false, LxAppDismissal.userDismissedCode)
            sendDone(callbackId)
            return
        }

        let urls = Array(panel.urls.prefix(selectionLimit))
        guard !urls.isEmpty else {
            let _ = onCallback(callbackId, false, LxAppDismissal.failureCode)
            sendDone(callbackId)
            return
        }

        let items = urls.compactMap { createMediaItem(url: $0, mode: mode) }
        guard !items.isEmpty,
              let data = try? JSONSerialization.data(withJSONObject: items, options: []),
              let json = String(data: data, encoding: .utf8) else {
            let _ = onCallback(callbackId, false, LxAppDismissal.failureCode)
            sendDone(callbackId)
            return
        }

        let _ = onCallback(callbackId, true, json)
        sendDone(callbackId)
    }

    @MainActor
    private static func configureOpenPanelTypes(_ panel: NSOpenPanel, mode: String) {
        switch mode {
        case "image":
            panel.allowedContentTypes = [.image]
        case "video":
            panel.allowedContentTypes = [.movie]
        default:
            panel.allowedContentTypes = [.image, .movie]
        }
    }

    private static func createMediaItem(url: URL, mode: String) -> [String: Any]? {
        guard url.isFileURL else { return nil }
        guard let fileType = detectFileType(url: url, preferredMode: mode) else { return nil }
        return [
            "uri": url.path,
            "fileType": fileType,
            "isOriginal": true
        ]
    }

    private static func detectFileType(url: URL, preferredMode: String) -> String? {
        if preferredMode == "image" { return "image" }
        if preferredMode == "video" { return "video" }

        if #available(macOS 11.0, *) {
            let ext = url.pathExtension.lowercased()
            if let type = UTType(filenameExtension: ext) {
                if type.conforms(to: .image) { return "image" }
                if type.conforms(to: .movie) || type.conforms(to: .audiovisualContent) { return "video" }
            }
        }

        return nil
    }
}
#endif
