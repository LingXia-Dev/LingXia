import Foundation
import UniformTypeIdentifiers
import CLingXiaRustAPI

/// A pasted or dropped file before it is copied into the page's lxapp: a file on disk, named
/// and typed by its path unless told, or a picture's bytes from the pasteboard.
enum GpuFileSource: Sendable {
    case file(URL, name: String? = nil, mime: String? = nil)
    case data(Data, name: String, mime: String)

    var name: String {
        switch self {
        case .file(let url, let name, _): name ?? url.lastPathComponent
        case .data(_, let name, _): name
        }
    }
}

enum GpuFileTransfer {
    /// Copies `sources` into page `token`'s lxapp temp storage off the main thread; `done` runs
    /// on the main thread with the copies and whether any were left out (past the limit, a
    /// folder, over the temp quota). The page sees only the copies, never a native path.
    static func copy(_ token: Int64, _ sources: [GpuFileSource],
                     done: @escaping @MainActor @Sendable ([GpuFrameHostFile], Bool) -> Void) {
        DispatchQueue.global(qos: .userInitiated).async {
            let taken = sources.prefix(GpuFrameInputLimits.transferFiles)
            var files: [GpuFrameHostFile] = []
            for source in taken {
                if let file = importFile(token, source) { files.append(file) }
            }
            let omitted = files.count < sources.count
            DispatchQueue.main.async { MainActor.assumeIsolated { done(files, omitted) } }
        }
    }

    private static let anchor: [UInt8] = [0]

    /// Copies one source now, on the calling thread; nil when it could not.
    static func importFile(_ token: Int64, _ source: GpuFileSource) -> GpuFrameHostFile? {
        let json: String
        switch source {
        case .file(let url, let name, let mime):
            // A sandboxed host reads a dragged file only inside its security scope.
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            let name = name ?? url.lastPathComponent
            let mime = mime ?? UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? ""
            // An empty slice still needs a real address: Rust's slices are never null.
            json = Self.anchor.withUnsafeBufferPointer { anchor in
                gpuPageImportFile(token, url.path, UnsafeBufferPointer(rebasing: anchor[0..<0]),
                                  name, mime).toString()
            }
        case .data(let data, let name, let mime):
            guard !data.isEmpty else { return nil }
            json = data.withUnsafeBytes { raw in
                gpuPageImportFile(token, "", raw.bindMemory(to: UInt8.self), name, mime).toString()
            }
        }
        guard !json.isEmpty else { return nil }
        return try? JSONDecoder().decode(GpuFrameHostFile.self, from: Data(json.utf8))
    }

    /// The frame contract's `FileDrop` JSON for `files`.
    static func dropJSON(_ files: [GpuFrameHostFile], omitted: Bool) -> String? {
        let drop = GpuFrameFileDrop(files: files, omitted: omitted ? ["files"] : nil)
        return (try? JSONEncoder().encode(drop)).flatMap { String(data: $0, encoding: .utf8) }
    }
}
