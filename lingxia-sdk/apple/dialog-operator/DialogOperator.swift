import CryptoKit
import Foundation
import Network
import UIKit
import XCTest

/// Reads the app's permission prompt and presses the one button the dev session names.
/// Nothing here presses a button on its own.
final class LingXiaDialogOperator: XCTestCase {
    /// The CLI fills this in with the build's own id.
    private static let build = "{{BUILD}}"
    private static let protocolVersion: UInt32 = 1
    private static let helloWithin: TimeInterval = 30

    func testServe() throws {
        continueAfterFailure = true
        // Without a monitor XCTest may answer an interrupting alert itself.
        addUIInterruptionMonitor(withDescription: "left to the developer") { _ in true }

        let environment = ProcessInfo.processInfo.environment
        guard let port = environment["LX_OPERATOR_PORT"].flatMap(UInt16.init),
            let nonce = environment["LX_OPERATOR_NONCE"],
            let peer = environment["LX_OPERATOR_KEY"].flatMap(Data.init(hex:)),
            let appId = environment["LX_OPERATOR_APP"], !appId.isEmpty
        else { return XCTFail("the dev session starts this operator") }

        let own = Curve25519.KeyAgreement.PrivateKey()
        let key = try Self.frameKey(own: own, peer: peer, port: port)
        let server = try Server(key: key, port: port, build: Self.build)
        guard server.listen(within: 10) else { return XCTFail("no listener on port \(port)") }
        print("LINGXIA-DIALOG-OPERATOR \(nonce) \(own.publicKey.rawRepresentation.hex)")
        fflush(stdout)

        guard server.authenticated(within: Self.helloWithin) else { return }
        let screen = Prompts(app: XCUIApplication(bundleIdentifier: appId))
        while let request = server.next() {
            do {
                server.reply(request.id, result: try screen.answer(request))
            } catch let refusal as Refusal {
                server.reply(request.id, refusal: refusal)
            } catch {
                server.reply(request.id, refusal: Refusal(code: "failed", message: "\(error)"))
            }
        }
    }

    private static func frameKey(
        own: Curve25519.KeyAgreement.PrivateKey, peer: Data, port: UInt16
    ) throws -> SymmetricKey {
        let shared = try own.sharedSecretFromKeyAgreement(
            with: Curve25519.KeyAgreement.PublicKey(rawRepresentation: peer))
        guard shared.withUnsafeBytes({ $0.contains { $0 != 0 } }) else {
            throw Refusal(code: "failed", message: "the dev session's key is not usable")
        }
        var info = peer + own.publicKey.rawRepresentation
        info.append(bigEndian: port)
        info.append(Data(build.utf8))
        info.append(bigEndian: protocolVersion)
        return shared.hkdfDerivedSymmetricKey(
            using: SHA256.self, salt: Data("lingxia dialog operator ios".utf8), sharedInfo: info,
            outputByteCount: 32)
    }
}

struct Refusal: Error {
    let code: String
    let message: String
}

struct Request {
    let id: Int
    let op: String
    let args: [String: Any]
    let canceled: () -> Bool
}

// MARK: - Prompts

private struct Prompts {
    let app: XCUIApplication
    private let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")
    private let scale = UIScreen.main.scale

    init(app: XCUIApplication) {
        self.app = app
    }

    func answer(_ request: Request) throws -> [String: Any] {
        switch request.op {
        case "prompt.read":
            return read()
        case "prompt.tap":
            return try tap(request)
        default:
            throw Refusal(code: "unsupported", message: "no operation \(request.op)")
        }
    }

    private func read() -> [String: Any] {
        let count = springboard.alerts.count
        var reading: [String: Any] = [
            "foreground": app.state == .runningForeground, "alerts": count,
        ]
        if count == 1, let alert = try? springboard.alerts.firstMatch.snapshot() {
            var texts: [[String: Any]] = []
            var buttons: [[String: Any]] = []
            collect(alert, &texts, &buttons)
            reading["alert"] = [
                "title": alert.label, "frame": bounds(alert.frame), "texts": texts,
                "buttons": buttons,
            ] as [String: Any]
        }
        return reading
    }

    private func collect(
        _ node: XCUIElementSnapshot, _ texts: inout [[String: Any]], _ buttons: inout [[String: Any]]
    ) {
        for child in node.children {
            let entry: [String: Any] = ["text": child.label, "frame": bounds(child.frame)]
            switch child.elementType {
            case .button: buttons.append(entry)
            case .staticText: texts.append(entry)
            default: collect(child, &texts, &buttons)
            }
        }
    }

    private func bounds(_ frame: CGRect) -> [Int] {
        [frame.minX, frame.minY, frame.width, frame.height].map { value in
            value.isFinite ? Int((value * scale).rounded()) : 0
        }
    }

    /// One tap, on the prompt `args.alert` describes and no other.
    private func tap(_ request: Request) throws -> [String: Any] {
        guard let expected = request.args["alert"] as? [String: Any],
            let index = request.args["button"] as? Int
        else { throw Refusal(code: "usage", message: "a tap names its prompt and button") }
        if UIAccessibility.isVoiceOverRunning {
            throw Refusal(
                code: "system_operator_unavailable",
                message: "VoiceOver is on, where a tap only moves its focus")
        }
        let now = read()
        guard now["foreground"] as? Bool == true else {
            throw Refusal(
                code: "system_dialog_not_owned", message: "the app under test is not in front")
        }
        guard let alert = now["alert"] as? NSDictionary, alert.isEqual(to: expected) else {
            throw Refusal(
                code: "stale", message: "the prompt changed since the snapshot; take a new one")
        }
        let label = ((expected["buttons"] as? [[String: Any]]).flatMap { buttons in
            buttons.indices.contains(index) ? buttons[index]["text"] as? String : nil
        })
        let button = springboard.alerts.firstMatch.buttons.element(boundBy: index)
        guard let label, button.exists, button.label == label else {
            throw Refusal(code: "stale", message: "the prompt's button is no longer there")
        }
        if request.canceled() { throw Refusal(code: "canceled", message: "canceled") }
        button.tap()

        var after = read()
        let deadline = Date().addingTimeInterval(3)
        while let up = after["alert"] as? NSDictionary, up.isEqual(to: expected), Date() < deadline {
            Thread.sleep(forTimeInterval: 0.2)
            after = read()
        }
        return after
    }
}

// MARK: - Transport

/// One authenticated connection on the phone's loopback; the frames are those of the CLI's `frame.rs`.
private final class Server: @unchecked Sendable {
    private static let maxFromCLI = 64 * 1024
    private static let hello: TimeInterval = 2
    private static let maxPending = 4

    private let key: SymmetricKey
    private let build: String
    private let listener: NWListener
    private let queue = DispatchQueue(label: "lingxia.dialog-operator")
    private let ready = DispatchSemaphore(value: 0)
    private let accepted = DispatchSemaphore(value: 0)
    private let arrived = DispatchSemaphore(value: 0)

    // On `queue` only.
    private var pending: [ObjectIdentifier: NWConnection] = [:]
    private var peer: NWConnection?
    private var clientNonce = ""
    private var serverNonce = ""
    private var received: UInt64 = 0
    private var sent: UInt64 = 0
    private var requests: [(id: Int, op: String, args: [String: Any])] = []
    private var canceled: Set<Int> = []
    private var closed = false

    init(key: SymmetricKey, port: UInt16, build: String) throws {
        self.key = key
        self.build = build
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(
            host: "127.0.0.1", port: NWEndpoint.Port(rawValue: port)!)
        listener = try NWListener(using: parameters)
    }

    func listen(within: TimeInterval) -> Bool {
        listener.stateUpdateHandler = { [ready] state in
            if case .ready = state { ready.signal() }
        }
        listener.newConnectionHandler = { [weak self] in self?.accept($0) }
        listener.start(queue: queue)
        return ready.wait(timeout: .now() + within) == .success
    }

    func authenticated(within: TimeInterval) -> Bool {
        let done = accepted.wait(timeout: .now() + within) == .success
        if !done { listener.cancel() }
        return done
    }

    /// The next request; nil once the connection is gone.
    func next() -> Request? {
        while true {
            // XCTest needs its main run loop between requests.
            while arrived.wait(timeout: .now()) != .success {
                RunLoop.current.run(until: Date().addingTimeInterval(0.02))
            }
            let (request, over) = queue.sync {
                (requests.isEmpty ? nil : requests.removeFirst(), closed)
            }
            if over { return nil }
            guard let request else { continue }
            return Request(id: request.id, op: request.op, args: request.args) { [weak self] in
                guard let self else { return true }
                return self.queue.sync { self.closed || self.canceled.contains(request.id) }
            }
        }
    }

    func reply(_ id: Int, result: [String: Any]) {
        send(["id": id, "result": result])
    }

    func reply(_ id: Int, refusal: Refusal) {
        send(["id": id, "error": ["code": refusal.code, "message": refusal.message]])
    }

    private func accept(_ connection: NWConnection) {
        guard peer == nil, pending.count < Self.maxPending else { return connection.cancel() }
        let id = ObjectIdentifier(connection)
        pending[id] = connection
        connection.start(queue: queue)
        queue.asyncAfter(deadline: .now() + Self.hello) { [weak self] in
            self?.pending.removeValue(forKey: id)?.cancel()
        }
        read(connection) { [weak self] mac, body in
            guard let self, self.peer == nil, self.pending[id] != nil,
                self.verifies(mac, [Data("c2s|hello|".utf8), body]),
                let message = Self.json(body), let hello = message["hello"] as? [String: Any],
                let nonce = hello["clientNonce"] as? String
            else { return connection.cancel() }
            self.pending.removeValue(forKey: id)
            self.pending.values.forEach { $0.cancel() }
            self.pending = [:]
            self.listener.cancel()
            self.peer = connection
            self.clientNonce = nonce
            self.serverNonce = Data((0..<16).map { _ in UInt8.random(in: 0...255) }).hex
            let answer = Self.data(["hello": ["serverNonce": self.serverNonce, "build": self.build]])
            self.write(answer, [Data("s2c|hello|".utf8), Data(nonce.utf8), answer])
            self.accepted.signal()
            self.listenForRequests(connection)
        }
    }

    private func listenForRequests(_ connection: NWConnection) {
        read(connection, lost: { [weak self] in self?.close() }) { [weak self] mac, body in
            guard let self else { return }
            guard self.verifies(mac, self.parts("c2s", self.received + 1, body)),
                let message = Self.json(body), let op = message["op"] as? String
            else { return self.close() }
            self.received += 1
            let args = message["args"] as? [String: Any] ?? [:]
            if op == "cancel" {
                if let id = args["id"] as? Int { self.canceled.insert(id) }
            } else if let id = message["id"] as? Int {
                self.requests.append((id, op, args))
                self.arrived.signal()
            }
            self.listenForRequests(connection)
        }
    }

    private func close() {
        guard !closed else { return }
        closed = true
        peer?.cancel()
        arrived.signal()
    }

    private func send(_ message: [String: Any]) {
        let body = Self.data(message)
        queue.sync {
            guard !closed else { return }
            sent += 1
            write(body, parts("s2c", sent, body))
        }
    }

    private func write(_ body: Data, _ authenticated: [Data]) {
        var frame = Data()
        frame.append(bigEndian: UInt32(body.count))
        frame.append(mac(authenticated))
        frame.append(body)
        peer?.send(content: frame, completion: .contentProcessed { _ in })
    }

    /// The length is checked before the body is read, the MAC before the body is parsed.
    private func read(
        _ connection: NWConnection, lost: @escaping () -> Void = {},
        then: @escaping (Data, Data) -> Void
    ) {
        connection.receive(minimumIncompleteLength: 36, maximumLength: 36) { header, _, _, _ in
            guard let header, header.count == 36 else {
                connection.cancel()
                return lost()
            }
            let length = header.prefix(4).reduce(0) { $0 << 8 | Int($1) }
            guard length > 0, length <= Self.maxFromCLI else {
                connection.cancel()
                return lost()
            }
            connection.receive(minimumIncompleteLength: length, maximumLength: length) {
                body, _, _, _ in
                guard let body, body.count == length else {
                    connection.cancel()
                    return lost()
                }
                then(Data(header.dropFirst(4)), body)
            }
        }
    }

    private func parts(_ direction: String, _ seq: UInt64, _ body: Data) -> [Data] {
        var number = Data()
        number.append(bigEndian: seq)
        return [
            Data("\(direction)|\(clientNonce)|\(serverNonce)|".utf8), number, Data("|".utf8), body,
        ]
    }

    private func mac(_ parts: [Data]) -> Data {
        var hmac = HMAC<SHA256>(key: key)
        parts.forEach { hmac.update(data: $0) }
        return Data(hmac.finalize())
    }

    private func verifies(_ code: Data, _ parts: [Data]) -> Bool {
        HMAC<SHA256>.isValidAuthenticationCode(
            code, authenticating: parts.reduce(Data(), +), using: key)
    }

    private static func json(_ data: Data) -> [String: Any]? {
        (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    private static func data(_ message: [String: Any]) -> Data {
        (try? JSONSerialization.data(withJSONObject: message)) ?? Data("{}".utf8)
    }
}

extension Data {
    fileprivate init?(hex: String) {
        let digits = Array(hex.utf8)
        guard digits.count.isMultiple(of: 2) else { return nil }
        var bytes = Data(capacity: digits.count / 2)
        for at in stride(from: 0, to: digits.count, by: 2) {
            guard let pair = String(bytes: digits[at..<at + 2], encoding: .ascii),
                let byte = UInt8(pair, radix: 16)
            else { return nil }
            bytes.append(byte)
        }
        self = bytes
    }

    fileprivate var hex: String { map { String(format: "%02x", $0) }.joined() }

    fileprivate mutating func append<T: FixedWidthInteger>(bigEndian value: T) {
        Swift.withUnsafeBytes(of: value.bigEndian) { append(contentsOf: $0) }
    }
}
