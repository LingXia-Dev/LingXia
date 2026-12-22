import Foundation
import lingxia

/// The echo extension's iOS and macOS side. Register it before the first lxapp opens:
/// `NativeExtensions.register(EchoModule())`.
@MainActor
final class EchoModule: NativeExtensionModule {
    let id = "com.example.echo"
    private var kept: [NativeExtensionReply] = []

    func call(method: String, payload: String, reply: NativeExtensionReply) {
        let object = try? JSONSerialization.jsonObject(with: Data(payload.utf8)) as? [String: Any]
        let text = object?["text"] as? String ?? ""
        switch text {
        case "":
            reply.reject(code: "EMPTY", message: "nothing to shout")
        case "bad":
            reply.resolve("not json")
        case "drop":
            return
        case "never":
            kept.append(reply)
            // The Rust side gave up: forget the reply, as a screen would dismiss itself.
            let key = ObjectIdentifier(reply)
            reply.onCancel { [weak self] in
                self?.kept.removeAll { ObjectIdentifier($0) == key }
            }
        case "later":
            DispatchQueue.global().async {
                reply.resolve(Self.message("LATER main=\(Thread.isMainThread)"))
            }
        default:
            reply.resolve(Self.message("\(text.uppercased()) method=\(method) main=\(Thread.isMainThread)"))
        }
    }

    nonisolated static func message(_ text: String) -> String {
        let data = try! JSONSerialization.data(withJSONObject: ["text": text])
        return String(decoding: data, as: UTF8.self)
    }
}
