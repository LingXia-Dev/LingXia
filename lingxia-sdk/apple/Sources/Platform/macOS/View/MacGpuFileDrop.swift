import Foundation
#if os(macOS)
import AppKit
import CLingXiaRustAPI

/// Files dragged from the desktop onto a GPU page: the `onDrop` element under the drag takes
/// them as copies in the page's lxapp temp storage.
extension GpuPageView {
    func registerFileDrops() {
        registerForDraggedTypes([.fileURL])
    }

    private func dragPixels(_ sender: any NSDraggingInfo) -> (Float, Float) {
        let point = convert(sender.draggingLocation, from: nil)
        let scale = pixelScale
        return (Float(point.x * scale), Float(point.y * scale))
    }

    private func fileDrag(_ sender: any NSDraggingInfo) -> NSDragOperation {
        guard !gpuPageInputBlocked(token),
              sender.draggingPasteboard.canReadObject(forClasses: [NSURL.self],
                                                      options: [.urlReadingFileURLsOnly: true])
        else {
            // Blocked mid-drag: the target it lit stops looking like one.
            _ = gpuPageFileDrag(token, false, 0, 0)
            return []
        }
        let (x, y) = dragPixels(sender)
        return gpuPageFileDrag(token, true, x, y) ? .copy : []
    }

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation { fileDrag(sender) }

    override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation { fileDrag(sender) }

    override func draggingExited(_ sender: (any NSDraggingInfo)?) {
        _ = gpuPageFileDrag(token, false, 0, 0)
    }

    override func prepareForDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        fileDrag(sender) == .copy
    }

    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        let urls = sender.draggingPasteboard.readObjects(
            forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        let (x, y) = dragPixels(sender)
        guard !urls.isEmpty, gpuPageFileDrag(token, true, x, y) else {
            _ = gpuPageFileDrag(token, false, 0, 0)
            return false
        }
        // The target keeps its drag-over look until the copies exist and the drop lands.
        GpuFileTransfer.copy(token, urls.map { .file($0) }) { [weak self] files, omitted in
            guard let self else { return }
            guard let drop = GpuFileTransfer.dropJSON(files, omitted: omitted) else {
                _ = gpuPageFileDrag(self.token, false, 0, 0)
                return
            }
            _ = gpuPageFileDrop(self.token, x, y, drop)
        }
        return true
    }
}
#endif
