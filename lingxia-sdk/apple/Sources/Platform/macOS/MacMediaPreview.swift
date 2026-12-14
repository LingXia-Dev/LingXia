#if os(macOS)
import CLingXiaRustAPI

// macOS draws `lx.media.preview` in Rust, on the window overlay; the bridge still names these.
extension LxAppMedia {
    nonisolated static func previewMedia(items_json: RustStr, callback_id: UInt64) -> Bool {
        false
    }

    nonisolated static func cancelPreview(callback_id: UInt64) -> Bool {
        false
    }
}
#endif
