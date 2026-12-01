import Foundation
import Network
import XCTest

/// Minimal XCUITest companion runner for `lingxia dev` / `lxdev` on iOS.
///
/// Runs as a separate UI-testing process granted cross-process input and
/// system-UI access by `testmanagerd`. Exposes a tiny newline-delimited HTTP/JSON
/// control surface on localhost (forwarded over USB by `lingxia dev`):
///   - GET  /health
///   - POST /tap           { "x": 120, "y": 300, "durationMs": 0 }
///   - POST /swipe         { "from": [x,y], "to": [x,y], "durationMs": 300 }
///   - POST /tapText       { "text": "Allow", "timeoutMs": 3000 }
///   - POST /dismissAlert  { "button": "OK" }
///   - POST /activateApp   { "bundleId": "com.example.app" }
final class LingXiaHarnessUITests: XCTestCase {
    private static let defaultPort: UInt16 = 8100

    override func setUpWithError() throws {
        continueAfterFailure = true
    }

    func testServe() throws {
        let portValue = ProcessInfo.processInfo.environment["LINGXIA_HARNESS_PORT"]
            .flatMap(UInt16.init) ?? Self.defaultPort
        guard let port = NWEndpoint.Port(rawValue: portValue) else {
            XCTFail("invalid LINGXIA_HARNESS_PORT: \(portValue)")
            return
        }

        let listener = try NWListener(using: .tcp, on: port)
        let queue = DispatchQueue(label: "dev.lingxia.ios-harness")
        listener.newConnectionHandler = { [weak self] connection in
            self?.handle(connection: connection, queue: queue)
        }
        listener.start(queue: queue)

        // Stay alive until `xcodebuild test-without-building` is stopped by `lingxia dev`.
        RunLoop.current.run()
    }

    private func handle(connection: NWConnection, queue: DispatchQueue) {
        connection.start(queue: queue)
        connection.receive(minimumIncompleteLength: 1, maximumLength: 65_536) { [weak self] data, _, _, error in
            guard let self, error == nil, let data, let raw = String(data: data, encoding: .utf8) else {
                connection.cancel()
                return
            }
            let (status, body) = self.route(rawHttp: raw)
            let response =
                "HTTP/1.1 \(status)\r\n" +
                "Content-Type: application/json\r\n" +
                "Content-Length: \(body.utf8.count)\r\n" +
                "Connection: close\r\n\r\n" +
                body
            connection.send(content: response.data(using: .utf8), completion: .contentProcessed { _ in
                connection.cancel()
            })
        }
    }

    private func route(rawHttp: String) -> (String, String) {
        let parts = rawHttp.components(separatedBy: "\r\n\r\n")
        let requestLine = parts.first?.components(separatedBy: "\r\n").first ?? ""
        let tokens = requestLine.split(separator: " ")
        guard tokens.count >= 2 else {
            return ("400 Bad Request", #"{"error":"malformed request"}"#)
        }
        let method = String(tokens[0])
        let path = String(tokens[1])
        let bodyString = parts.count > 1 ? parts[1] : "{}"
        let payload = (try? JSONSerialization.jsonObject(with: Data(bodyString.utf8))) as? [String: Any] ?? [:]

        if method == "GET" && path == "/health" {
            return ("200 OK", #"{"ok":true,"harness":"xcuitest"}"#)
        }
        guard method == "POST" else {
            return ("405 Method Not Allowed", #"{"error":"method not allowed"}"#)
        }

        var result: [String: Any] = ["ok": true]
        var failure: String?

        DispatchQueue.main.sync {
            let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")
            switch path {
            case "/tap":
                guard let x = payload["x"] as? Double, let y = payload["y"] as? Double else {
                    failure = "x and y are required"
                    return
                }
                let duration = (payload["durationMs"] as? Double ?? 0) / 1000.0
                let origin = springboard.coordinate(withNormalizedOffset: .zero)
                let point = origin.withOffset(CGVector(dx: x, dy: y))
                if duration > 0 {
                    point.press(forDuration: duration)
                } else {
                    point.tap()
                }
                result["point"] = [x, y]

            case "/swipe":
                guard let from = payload["from"] as? [Double], from.count == 2,
                      let to = payload["to"] as? [Double], to.count == 2 else {
                    failure = "from and to [x, y] are required"
                    return
                }
                let duration = max(0.05, (payload["durationMs"] as? Double ?? 300) / 1000.0)
                let origin = springboard.coordinate(withNormalizedOffset: .zero)
                let start = origin.withOffset(CGVector(dx: from[0], dy: from[1]))
                let end = origin.withOffset(CGVector(dx: to[0], dy: to[1]))
                start.press(forDuration: 0.02, thenDragTo: end, withVelocity: .default, thenHoldForDuration: 0.0)
                result["durationMs"] = duration * 1000.0

            case "/tapText":
                guard let text = payload["text"] as? String, !text.isEmpty else {
                    failure = "text is required"
                    return
                }
                let timeout = (payload["timeoutMs"] as? Double ?? 3000) / 1000.0
                let predicate = NSPredicate(format: "label == %@ OR title == %@", text, text)
                let targetApp: XCUIApplication
                if let bid = payload["bundleId"] as? String, !bid.isEmpty {
                    targetApp = XCUIApplication(bundleIdentifier: bid)
                } else {
                    targetApp = springboard
                }
                let element = targetApp.descendants(matching: .any).matching(predicate).firstMatch
                if element.waitForExistence(timeout: timeout) {
                    element.tap()
                } else if targetApp !== springboard {
                    let fallback = springboard.descendants(matching: .any).matching(predicate).firstMatch
                    if fallback.waitForExistence(timeout: 1.0) {
                        fallback.tap()
                    } else {
                        failure = "element with text '\(text)' not found within \(Int(timeout * 1000))ms"
                    }
                } else {
                    failure = "element with text '\(text)' not found within \(Int(timeout * 1000))ms"
                }

            case "/dismissAlert":
                let buttonName = payload["button"] as? String
                let alert = springboard.alerts.firstMatch
                if !alert.waitForExistence(timeout: 2.0) {
                    failure = "no system alert visible"
                    return
                }
                let button = buttonName.map { alert.buttons[$0] } ?? alert.buttons.firstMatch
                if button.exists {
                    button.tap()
                } else {
                    failure = "alert button not found"
                }

            case "/activateApp":
                guard let bundleId = payload["bundleId"] as? String, !bundleId.isEmpty else {
                    failure = "bundleId is required"
                    return
                }
                XCUIApplication(bundleIdentifier: bundleId).activate()
                result["bundleId"] = bundleId

            default:
                failure = "unknown path: \(path)"
            }
        }

        if let failure {
            let errData = (try? JSONSerialization.data(withJSONObject: ["ok": false, "error": failure])) ?? Data()
            return ("400 Bad Request", String(data: errData, encoding: .utf8) ?? #"{"ok":false}"#)
        }
        let okData = (try? JSONSerialization.data(withJSONObject: result)) ?? Data()
        return ("200 OK", String(data: okData, encoding: .utf8) ?? #"{"ok":true}"#)
    }
}
