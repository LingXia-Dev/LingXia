import Foundation

struct LxAppGeneratedAppConfig: Decodable, Sendable {
    let productName: String
    let productVersion: String?
    let lingxiaId: String?
    let lingxiaServer: String?
    let homeAppId: String?
    let homeAppVersion: String?
    let capabilities: LxAppGeneratedCapabilitiesConfig?
    let settingsDestination: LxAppGeneratedSettingsDestination?
}

enum LxAppGeneratedSettingsDestination: Decodable, Sendable {
    case controlAppPage(appId: String, page: String, query: [String: LxAppJSONValue]?)
    case browserControlPage(route: String, query: [String: LxAppJSONValue]?)
    case nativeAction(actionId: String)

    private enum Kind: String, Decodable {
        case controlAppPage
        case browserControlPage
        case nativeAction
    }

    private enum CodingKeys: String, CodingKey {
        case kind
        case appId
        case page
        case query
        case route
        case actionId
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        switch try container.decode(Kind.self, forKey: .kind) {
        case .controlAppPage:
            self = .controlAppPage(
                appId: try container.decode(String.self, forKey: .appId),
                page: try container.decode(String.self, forKey: .page),
                query: try container.decodeIfPresent(
                    [String: LxAppJSONValue].self,
                    forKey: .query
                )
            )
        case .browserControlPage:
            self = .browserControlPage(
                route: try container.decode(String.self, forKey: .route),
                query: try container.decodeIfPresent(
                    [String: LxAppJSONValue].self,
                    forKey: .query
                )
            )
        case .nativeAction:
            self = .nativeAction(
                actionId: try container.decode(String.self, forKey: .actionId)
            )
        }
    }
}

struct LxAppGeneratedCapabilitiesConfig: Decodable, Sendable {
    let terminal: Bool?
}

struct LxAppUIConfig: Decodable, Sendable {
    let launch: Launch
    let surfaces: [Surface]
    let activators: [Activator]

    struct Launch: Decodable, Sendable {
        let initialSurface: String
        let openOnLaunch: Bool?
        /// Tray-exclusive apps (no dock icon). Backed statically by LSUIElement in
        /// Info.plist; this drives the matching .accessory activation policy.
        let hideDockIcon: Bool?
    }

    struct Surface: Decodable, Sendable {
        let id: String
        let role: Role
        /// As declared; read `edge` for the side it docks at now.
        let declaredEdge: DeclaredEdge?
        let attachTo: String?
        let size: Size?
        let anchor: Anchor?
        let resizable: Bool?
        let showTrafficLights: Bool?
        let content: Content
        /// Availability filter. nil/empty = every platform; otherwise the concrete
        /// platforms it's available on (macos/windows/ios/android/harmony).
        let platforms: [String]?

        enum CodingKeys: String, CodingKey {
            case id, role, attachTo, size, anchor, resizable, showTrafficLights, content, platforms
            case declaredEdge = "edge"
        }

        /// The declared edge resolved for the current display direction.
        var edge: Edge? { declaredEdge?.physical }

        func isAvailable(on platform: String) -> Bool {
            guard let platforms, !platforms.isEmpty else { return true }
            return platforms.contains { $0.caseInsensitiveCompare(platform) == .orderedSame }
        }
    }

    enum Role: String, Decodable, Sendable {
        case main
        case aside
        case float
    }

    /// A physical dock side, resolved from a declared edge when it docks.
    enum Edge: String, Sendable {
        case left
        case right
        case top
        case bottom

        /// The inline end in the display language's direction: where an aside docks by default.
        static var inlineEnd: Edge { displayRightToLeft ? .left : .right }

        static var inlineStart: Edge { displayRightToLeft ? .right : .left }

        private static var displayRightToLeft: Bool {
            Locale.characterDirection(forLanguage: Lingxia.displayLanguage) == .rightToLeft
        }
    }

    /// An edge as `ui.json` declares it; `start` and `end` follow the display language.
    enum DeclaredEdge: String, Decodable, Sendable {
        case start
        case end
        case top
        case bottom

        /// The side to dock at now, for the current display direction.
        var physical: Edge {
            switch self {
            case .start: return .inlineStart
            case .end: return .inlineEnd
            case .top: return .top
            case .bottom: return .bottom
            }
        }
    }

    enum Anchor: String, Decodable, Sendable {
        case activator
    }

    struct Size: Decodable, Sendable {
        let width: Double?
        let height: Double?
    }

    struct Content: Decodable, Sendable {
        let kind: Kind
        let appId: String?
        let page: String?
        let query: [String: LxAppJSONValue]?
        /// Resolved runtime route retained for compatibility with internal
        /// registrations; generated host config uses `page` + `query`.
        let path: String?
        let url: String?
        let name: NativeName?
        let instanceKey: String?

        enum Kind: String, Decodable, Sendable {
            case lxapp
            case page
            case url
            case native
        }

        enum NativeName: String, Decodable, Sendable {
            case terminal
            case browser
        }

        var isNativeTerminal: Bool { kind == .native && name == .terminal }
        var isNativeBrowser: Bool { kind == .native && name == .browser }

        func resolvedLxAppPath(main: Bool) throws -> String {
            guard kind == .lxapp else { return "" }
            guard page != nil || query != nil else { return path ?? "" }
            guard let appId, !appId.isEmpty else {
                throw LxAppUIError.invalidConfig("lxapp content has no appId")
            }
            let queryJSON: String
            if let query {
                let data = try JSONEncoder().encode(query)
                queryJSON = String(data: data, encoding: .utf8) ?? ""
            } else {
                queryJSON = ""
            }
            let result = resolveLxAppPageTarget(appId, page ?? "", queryJSON, main)
            guard result.ok else {
                throw LxAppUIError.invalidConfig(
                    "cannot resolve page \(page ?? "<initial>") for \(appId): \(result.error.toString())"
                )
            }
            return result.path.toString()
        }
    }

    struct Activator: Decodable, Sendable {
        let id: String
        let kind: Kind
        let hostSurface: String?
        let label: String?
        let icon: String?
        let action: Action

        enum Kind: String, Decodable, Sendable {
            case menuBarItem
            case sidebarItem
            case toolbarItem
            case titlebarItem
            case appActivation
        }
    }

    struct Action: Decodable, Sendable {
        let kind: Kind
        let surface: String

        enum Kind: String, Decodable, Sendable {
            case toggleSurface
            case openSurface
        }
    }
}

struct LxAppGeneratedBundleConfig: Sendable {
    let app: LxAppGeneratedAppConfig
    let ui: LxAppUIConfig
    let appURL: URL
    let uiURL: URL
}

struct LxAppUIError: Error, LocalizedError, Sendable {
    let message: String

    var errorDescription: String? { message }

    static func missingResource(_ name: String) -> LxAppUIError {
        LxAppUIError(message: "Missing required bundle resource: \(name)")
    }

    static func invalidConfig(_ message: String) -> LxAppUIError {
        LxAppUIError(message: "Invalid app UI config: \(message)")
    }

    static func unsupported(_ message: String) -> LxAppUIError {
        LxAppUIError(message: "Unsupported app UI config: \(message)")
    }
}
