import Foundation
#if os(iOS)
import UIKit
import UniformTypeIdentifiers
import CLingXiaRustAPI

/// Files and pictures dragged from another app onto a GPU page: the `onDrop` element under the
/// drag takes them as copies in the page's lxapp temp storage.
extension GpuPageView: UIDropInteractionDelegate {
    func registerFileDrops() {
        addInteraction(UIDropInteraction(delegate: self))
    }

    /// The type a dragged item is copied as: a file or a picture, never a link, and text only when
    /// it is a named file (a dragged link carries a suggested name too).
    private static func fileType(_ provider: NSItemProvider) -> UTType? {
        let types = provider.registeredTypeIdentifiers.compactMap { UTType($0) }
        // A picture dragged from a web page carries its link too: the picture is the file.
        let link = types.contains { $0.conforms(to: .url) && !$0.conforms(to: .fileURL) }
        let named = provider.suggestedName != nil && !link
        return types.first {
            $0.conforms(to: .data) && !$0.conforms(to: .url) && (named || !$0.conforms(to: .text))
        }
    }

    private func dropPixels(_ session: any UIDropSession) -> (Float, Float) {
        let point = session.location(in: self)
        let scale = window?.screen.scale ?? UIScreen.main.scale
        return (Float(point.x * scale), Float(point.y * scale))
    }

    private func fileDrag(_ session: any UIDropSession) -> Bool {
        guard !gpuPageInputBlocked(token),
              session.items.contains(where: { Self.fileType($0.itemProvider) != nil })
        else {
            // Blocked mid-drag: the target it lit stops looking like one.
            _ = gpuPageFileDrag(token, false, 0, 0)
            return false
        }
        let (x, y) = dropPixels(session)
        return gpuPageFileDrag(token, true, x, y)
    }

    func dropInteraction(_ interaction: UIDropInteraction, canHandle session: any UIDropSession) -> Bool {
        session.items.contains { Self.fileType($0.itemProvider) != nil }
    }

    func dropInteraction(_ interaction: UIDropInteraction,
                         sessionDidUpdate session: any UIDropSession) -> UIDropProposal {
        UIDropProposal(operation: fileDrag(session) ? .copy : .cancel)
    }

    func dropInteraction(_ interaction: UIDropInteraction, sessionDidExit session: any UIDropSession) {
        _ = gpuPageFileDrag(token, false, 0, 0)
    }

    func dropInteraction(_ interaction: UIDropInteraction, sessionDidEnd session: any UIDropSession) {
        if !fileDropPending { _ = gpuPageFileDrag(token, false, 0, 0) }
    }

    func dropInteraction(_ interaction: UIDropInteraction, performDrop session: any UIDropSession) {
        let items = session.items.compactMap { item in
            Self.fileType(item.itemProvider).map { (item.itemProvider, $0) }
        }
        let (x, y) = dropPixels(session)
        guard !items.isEmpty, fileDrag(session) else {
            _ = gpuPageFileDrag(token, false, 0, 0)
            return
        }
        // The target keeps its drag-over look until the copies exist and the drop lands.
        fileDropPending = true
        GpuFileTransfer.copy(token, items) { [weak self] files, omitted in
            guard let self else { return }
            self.fileDropPending = false
            guard let drop = GpuFileTransfer.dropJSON(files, omitted: omitted) else {
                _ = gpuPageFileDrag(self.token, false, 0, 0)
                return
            }
            _ = gpuPageFileDrop(self.token, x, y, drop)
        }
    }
}

extension GpuFileTransfer {
    /// Copies dragged items, each as its type, at most `transferFiles`; `done` runs on the main
    /// thread as for `copy(_:_:done:)`. A provider's file exists only while its handler runs, so
    /// each is copied there, off the main thread.
    static func copy(_ token: Int64, _ items: [(NSItemProvider, UTType)],
                     done: @escaping @MainActor @Sendable ([GpuFrameHostFile], Bool) -> Void) {
        let taken = items.prefix(GpuFrameInputLimits.transferFiles)
        let copies = GpuFileCopies(count: taken.count)
        let group = DispatchGroup()
        for (index, (provider, type)) in taken.enumerated() {
            // The copy's extension comes from its name: a suggested name may have none.
            let name = provider.suggestedName.map { name in
                guard (name as NSString).pathExtension.isEmpty,
                      let ext = type.preferredFilenameExtension else { return name }
                return "\(name).\(ext)"
            }
            let mime = type.preferredMIMEType
            group.enter()
            _ = provider.loadFileRepresentation(forTypeIdentifier: type.identifier) { url, _ in
                if let url {
                    copies.set(index, importFile(token, .file(url, name: name, mime: mime)))
                }
                group.leave()
            }
        }
        let count = items.count
        group.notify(queue: .main) {
            MainActor.assumeIsolated {
                let files = copies.files
                done(files, files.count < count)
            }
        }
    }
}

/// The copies of one drop, in the order of its items, filled from the providers' threads.
private final class GpuFileCopies: @unchecked Sendable {
    private let lock = NSLock()
    private var slots: [GpuFrameHostFile?]

    init(count: Int) { slots = Array(repeating: nil, count: count) }

    func set(_ index: Int, _ file: GpuFrameHostFile?) {
        lock.lock()
        slots[index] = file
        lock.unlock()
    }

    var files: [GpuFrameHostFile] {
        lock.lock()
        defer { lock.unlock() }
        return slots.compactMap { $0 }
    }
}
#endif
