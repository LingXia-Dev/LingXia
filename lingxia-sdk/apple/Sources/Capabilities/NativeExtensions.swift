import Foundation
import CLingXiaRustAPI

/// The platform side of a native extension. Register it with `NativeExtensions.register`
/// before the first lxapp opens.
@MainActor
public protocol NativeExtensionModule: AnyObject {
    /// The extension id from its `Cargo.toml`.
    var id: String { get }

    /// Handles `method` with a JSON `payload`, on the main thread: hand slow work to another
    /// queue. Answer `reply` once, from any thread.
    func call(method: String, payload: String, reply: NativeExtensionReply)
}

/// The answer to one call from an extension's Rust side; only the first answer counts. A reply
/// released unanswered refuses the call with `E_INTERNAL`; one kept unanswered fails `E_TIMEOUT`
/// at the call's deadline.
public final class NativeExtensionReply: @unchecked Sendable {
    private let callId: UInt64
    private let name: String
    private let lock = NSLock()
    private var answered = false

    init(callId: UInt64, name: String) {
        self.callId = callId
        self.name = name
    }

    deinit {
        if first() {
            _ = nativeExtensionReject(callId, "E_INTERNAL", "\(name) dropped its reply unanswered")
        }
    }

    /// Answers with a JSON value.
    public func resolve(_ json: String) {
        if first() {
            _ = nativeExtensionResolve(callId, json)
        }
    }

    /// Refuses with a `code` the Rust side matches on.
    public func reject(code: String, message: String) {
        if first() {
            _ = nativeExtensionReject(callId, code, message)
        }
    }

    private func first() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if answered {
            return false
        }
        answered = true
        return true
    }
}

/// Routes calls from native extensions' Rust sides to their modules.
public enum NativeExtensions {
    @MainActor private static var modules: [String: any NativeExtensionModule] = [:]

    /// Registers `module` for its extension id; a second module for one id replaces the first.
    @MainActor public static func register(_ module: any NativeExtensionModule) {
        if modules.updateValue(module, forKey: module.id) != nil {
            _ = LXLog.warn("native extension \(module.id) registered twice; the last module answers", category: "NativeExtensions")
        }
    }

    nonisolated static func call(extension_id: RustStr, method: RustStr, payload: RustStr, call_id: UInt64) {
        let id = extension_id.toString()
        let method = method.toString()
        let payload = payload.toString()
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                let reply = NativeExtensionReply(callId: call_id, name: "\(id).\(method)")
                guard let module = modules[id] else {
                    reply.reject(code: "E_NOT_SUPPORTED", message: "no platform module for native extension \(id)")
                    return
                }
                module.call(method: method, payload: payload, reply: reply)
            }
        }
    }
}
