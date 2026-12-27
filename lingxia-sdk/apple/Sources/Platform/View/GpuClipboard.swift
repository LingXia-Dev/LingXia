import Foundation

/// The `html` flavor of the system clipboard, which names no encoding of its own: other apps read
/// letters beyond ASCII right only when the text says it is UTF-8.
enum GpuClipboardHtml {
    private static let mark = #"<meta charset="utf-8">"#

    static func written(_ html: String) -> String {
        html.utf8.allSatisfy { $0 < 0x80 } ? html : mark + html
    }

    /// A page gets back what it wrote.
    static func read(_ html: String) -> String {
        html.hasPrefix(mark) ? String(html.dropFirst(mark.count)) : html
    }
}
