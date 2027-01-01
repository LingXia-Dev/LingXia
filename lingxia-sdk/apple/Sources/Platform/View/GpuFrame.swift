// Generated from contracts/view/schema.json; do not edit.
// The frame contract every Apple platform decodes: snapshot = FrameSnapshot, semanticNode = SemanticNode, automationRequest = AutomationRequest, automationElement = AutomationElement, automationQueryAll = AutomationQueryAll, automationTree = AutomationTree, automationFrame = AutomationFrame, automationCall = AutomationCall, automationResult = AutomationResult, inputRequest = InputRequest, inputReply = InputReply, copySelection = CopyReply, semanticRoots = SemanticRoots, textMenu = TextMenu.
import Foundation

/// Any JSON value, for contract fields typed `any`.
public enum GpuJSON: Codable, Sendable, Equatable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([GpuJSON])
    case object([String: GpuJSON])

    public init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() { self = .null }
        else if let value = try? container.decode(Bool.self) { self = .bool(value) }
        else if let value = try? container.decode(Double.self) { self = .number(value) }
        else if let value = try? container.decode(String.self) { self = .string(value) }
        else if let value = try? container.decode([GpuJSON].self) { self = .array(value) }
        else { self = .object(try container.decode([String: GpuJSON].self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        switch self {
        case .null: try container.encodeNil()
        case .bool(let value): try container.encode(value)
        case .number(let value): try container.encode(value)
        case .string(let value): try container.encode(value)
        case .array(let value): try container.encode(value)
        case .object(let value): try container.encode(value)
        }
    }
}

/// `VideoOrientation` values.
public enum GpuFrameVideoOrientation: String, Sendable {
    case landscape = "landscape"
    case portrait = "portrait"
}

/// `ScrollAxis` values.
public enum GpuFrameScrollAxis: String, Sendable {
    case horizontal = "horizontal"
    case vertical = "vertical"
}

/// `Keyboard` values.
public enum GpuFrameKeyboard: String, Sendable {
    case text = "text"
    case number = "number"
    case email = "email"
    case phone = "phone"
    case search = "search"
    case decimal = "decimal"
}

/// `Capitalize` values.
public enum GpuFrameCapitalize: String, Sendable {
    case none = "none"
    case sentences = "sentences"
    case words = "words"
    case characters = "characters"
}

/// `ReturnKey` values.
public enum GpuFrameReturnKey: String, Sendable {
    case newline = "newline"
    case done = "done"
    case go = "go"
    case next = "next"
    case previous = "previous"
    case search = "search"
    case send = "send"
}

/// `PickerKind` values.
public enum GpuFramePickerKind: String, Sendable {
    case date = "date"
    case time = "time"
}

/// `MenuAction` values.
public enum GpuFrameMenuAction: String, Sendable {
    case cut = "cut"
    case copy = "copy"
    case paste = "paste"
    case selectAll = "selectAll"
    case undo = "undo"
    case redo = "redo"
}

/// `GlassTier` values.
public enum GpuFrameGlassTier: String, Sendable {
    case solid = "solid"
    case glass = "glass"
}

/// `GlassSolidBy` values.
public enum GpuFrameGlassSolidBy: String, Sendable {
    case cpu = "cpu"
    case accessibility = "accessibility"
    case theme = "theme"
    case test = "test"
    case device = "device"
    case size = "size"
}

/// `FrameSnapshot` in the frame contract.
public struct GpuFrameFrameSnapshot: Decodable, Sendable {
    public let generation: UInt64
    public let nodes: [GpuFrameNode]
    public let images: [GpuFrameImageSource]
    public let metrics: GpuFrameFrameMetrics
    public let feedback: GpuFrameFeedbackStyle

    enum CodingKeys: String, CodingKey {
        case generation = "generation"
        case nodes = "nodes"
        case images = "images"
        case metrics = "metrics"
        case feedback = "feedback"
    }
}

/// `ImageSource` in the frame contract.
public struct GpuFrameImageSource: Decodable, Sendable {
    public let source: String
    public let retryKey: String

    enum CodingKeys: String, CodingKey {
        case source = "source"
        case retryKey = "retryKey"
    }
}

/// `FrameMetrics` in the frame contract.
public struct GpuFrameFrameMetrics: Decodable, Sendable {
    public let generation: UInt64
    public let totalUs: UInt64
    public let viewUs: UInt64
    public let viewEvalUs: UInt64
    public let viewTransferUs: UInt64
    public let viewDecodeUs: UInt64
    public let wireValues: UInt64
    public let layoutUs: UInt64
    public let textUs: UInt64
    public let composeUs: UInt64
    public let buildUs: UInt64
    public let viewPasses: UInt32
    public let layoutPasses: UInt32
    public let nodes: UInt64
    public let paints: UInt64
    public let animationFrames: UInt64
    public let frameCallbacks: UInt64
    public let ghosts: UInt64?
    public let layoutMotions: UInt64?
    public let cost: GpuFrameFrameCost
    public let imageCacheBytes: UInt64?
    public let imageBitmapBytes: UInt64?
    public let presenterSingleTarget: Bool?
    public let activations: UInt64?
    public let droppedActivations: UInt64?
    public let composite: GpuFrameCompositeStats?
    public let backdropCache: GpuFrameBackdropCacheStats?
    public let viewPhases: GpuFrameViewPhases?
    public let videoOrientation: String?
    public let videoFullscreen: Bool?
    public let topLayerOpen: Bool?
    public let chromeSnapshot: UInt64?
    public let renderer: String?
    public let renderThread: Bool?
    public let backend: String?

    enum CodingKeys: String, CodingKey {
        case generation = "generation"
        case totalUs = "totalUs"
        case viewUs = "viewUs"
        case viewEvalUs = "viewEvalUs"
        case viewTransferUs = "viewTransferUs"
        case viewDecodeUs = "viewDecodeUs"
        case wireValues = "wireValues"
        case layoutUs = "layoutUs"
        case textUs = "textUs"
        case composeUs = "composeUs"
        case buildUs = "buildUs"
        case viewPasses = "viewPasses"
        case layoutPasses = "layoutPasses"
        case nodes = "nodes"
        case paints = "paints"
        case animationFrames = "animationFrames"
        case frameCallbacks = "frameCallbacks"
        case ghosts = "ghosts"
        case layoutMotions = "layoutMotions"
        case cost = "cost"
        case imageCacheBytes = "imageCacheBytes"
        case imageBitmapBytes = "imageBitmapBytes"
        case presenterSingleTarget = "presenterSingleTarget"
        case activations = "activations"
        case droppedActivations = "droppedActivations"
        case composite = "composite"
        case backdropCache = "backdropCache"
        case viewPhases = "viewPhases"
        case videoOrientation = "videoOrientation"
        case videoFullscreen = "videoFullscreen"
        case topLayerOpen = "topLayerOpen"
        case chromeSnapshot = "chromeSnapshot"
        case renderer = "renderer"
        case renderThread = "renderThread"
        case backend = "backend"
    }
}

/// `ViewPhases` in the frame contract.
public struct GpuFrameViewPhases: Decodable, Sendable {
    public let render: UInt64
    public let resolve: UInt64
    public let recall: UInt64
    public let rows: UInt64
    public let encode: UInt64
    public let windows: UInt64
    public let commit: UInt64
    public let h: UInt64

    enum CodingKeys: String, CodingKey {
        case render = "render"
        case resolve = "resolve"
        case recall = "recall"
        case rows = "rows"
        case encode = "encode"
        case windows = "windows"
        case commit = "commit"
        case h = "h"
    }
}

/// `FrameCost` in the frame contract.
public struct GpuFrameFrameCost: Decodable, Sendable {
    public let nodes: UInt64
    public let paints: UInt64
    public let glyphs: UInt64
    public let vectorElements: UInt64
    public let layers: UInt64
    public let backdrops: UInt64
    public let shadows: UInt64
    public let images: UInt64
    public let imagePixels: UInt64
    public let outlineGlyphs: UInt64

    enum CodingKeys: String, CodingKey {
        case nodes = "nodes"
        case paints = "paints"
        case glyphs = "glyphs"
        case vectorElements = "vectorElements"
        case layers = "layers"
        case backdrops = "backdrops"
        case shadows = "shadows"
        case images = "images"
        case imagePixels = "imagePixels"
        case outlineGlyphs = "outlineGlyphs"
    }
}

/// `FeedbackStyle` in the frame contract.
public struct GpuFrameFeedbackStyle: Decodable, Sendable {
    public let pressOverlay: UInt32
    public let focusRing: UInt32
    public let focusRingWidth: Float
    public let selectionHandle: UInt32
    public let noticeBackground: UInt32
    public let noticeText: UInt32

    enum CodingKeys: String, CodingKey {
        case pressOverlay = "pressOverlay"
        case focusRing = "focusRing"
        case focusRingWidth = "focusRingWidth"
        case selectionHandle = "selectionHandle"
        case noticeBackground = "noticeBackground"
        case noticeText = "noticeText"
    }
}

/// `Node` in the frame contract.
public struct GpuFrameNode: Decodable, Sendable {
    public let identity: String
    public let tag: String
    public let testId: String
    public let text: String
    public let bounds: [Float]
    public let visibleBounds: [Float]
    public let selectable: String?
    public let textSelection: GpuFrameInputGeometry?
    public let selectionRange: [UInt32]?
    public let hitRects: [[Float]]?
    public let clips: [GpuFrameClip]?
    public let scroll: GpuFrameScroll?
    public let onClick: UInt64?
    public let checked: Bool?
    public let mixed: Bool?
    public let range: GpuFrameSlider?
    public let scrollParent: String?
    public let accessibilityLabel: String?
    public let accessibilityHidden: Bool?
    public let role: String?
    public let headingLevel: UInt8?
    public let ariaLevel: UInt8?
    public let ariaCurrent: String?
    public let liveRegion: String?
    public let select: GpuFrameSelect?
    public let buttonContent: String?
    public let radii: [[Float]]?
    public let radius: Float
    public let contentClip: GpuFrameClip?
    public let controlBounds: [Float]?
    public let input: GpuFrameInput?
    public let clipsChildren: Bool?
    public let pressedStyle: Bool?
    public let focusStyle: Bool?
    public let order: UInt32

    enum CodingKeys: String, CodingKey {
        case identity = "identity"
        case tag = "tag"
        case testId = "testId"
        case text = "text"
        case bounds = "bounds"
        case visibleBounds = "visibleBounds"
        case selectable = "selectable"
        case textSelection = "textSelection"
        case selectionRange = "selectionRange"
        case hitRects = "hitRects"
        case clips = "clips"
        case scroll = "scroll"
        case onClick = "onClick"
        case checked = "checked"
        case mixed = "mixed"
        case range = "range"
        case scrollParent = "scrollParent"
        case accessibilityLabel = "accessibilityLabel"
        case accessibilityHidden = "accessibilityHidden"
        case role = "role"
        case headingLevel = "headingLevel"
        case ariaLevel = "ariaLevel"
        case ariaCurrent = "ariaCurrent"
        case liveRegion = "liveRegion"
        case select = "select"
        case buttonContent = "buttonContent"
        case radii = "radii"
        case radius = "radius"
        case contentClip = "contentClip"
        case controlBounds = "controlBounds"
        case input = "input"
        case clipsChildren = "clipsChildren"
        case pressedStyle = "pressedStyle"
        case focusStyle = "focusStyle"
        case order = "order"
    }
}

/// `Clip` in the frame contract.
public struct GpuFrameClip: Decodable, Sendable {
    public let radii: [[Float]]?
    public let bounds: [Float]
    public let radius: Float
    public let transform: [Double]?

    enum CodingKeys: String, CodingKey {
        case radii = "radii"
        case bounds = "bounds"
        case radius = "radius"
        case transform = "transform"
    }
}

/// `Scroll` in the frame contract.
public struct GpuFrameScroll: Decodable, Sendable {
    public let rtl: Bool?
    public let contain: Bool?
    public let axis: String
    public let id: String
    public let parent: String?
    public let offset: Float
    public let maxOffset: Float

    enum CodingKeys: String, CodingKey {
        case rtl = "rtl"
        case contain = "contain"
        case axis = "axis"
        case id = "id"
        case parent = "parent"
        case offset = "offset"
        case maxOffset = "maxOffset"
    }
}

/// `InputGeometry` in the frame contract.
public struct GpuFrameInputGeometry: Decodable, Sendable {
    public let anchor: [Float]
    public let caret: [Float]
    public let contentBounds: [Float]
    public let selection: [[Float]]
    public let composition: [[Float]]

    enum CodingKeys: String, CodingKey {
        case anchor = "anchor"
        case caret = "caret"
        case contentBounds = "contentBounds"
        case selection = "selection"
        case composition = "composition"
    }
}

/// `Slider` in the frame contract.
public struct GpuFrameSlider: Decodable, Sendable {
    public let min: Double
    public let max: Double
    public let step: Double
    public let value: Double
    public let inset: [Float]
    public let enabled: Bool
    public let onChange: UInt64?
    public let secondary: Double?
    public let text: String?

    enum CodingKeys: String, CodingKey {
        case min = "min"
        case max = "max"
        case step = "step"
        case value = "value"
        case inset = "inset"
        case enabled = "enabled"
        case onChange = "onChange"
        case secondary = "secondary"
        case text = "text"
    }
}

/// `Select` in the frame contract.
public struct GpuFrameSelect: Decodable, Sendable {
    public let options: [GpuFrameSelectOption]
    public let selected: UInt64?
    public let onSelect: UInt64?

    enum CodingKeys: String, CodingKey {
        case options = "options"
        case selected = "selected"
        case onSelect = "onSelect"
    }
}

/// `SelectOption` in the frame contract.
public struct GpuFrameSelectOption: Decodable, Sendable {
    public let value: String
    public let label: String
    public let enabled: Bool
    public let group: String?

    enum CodingKeys: String, CodingKey {
        case value = "value"
        case label = "label"
        case enabled = "enabled"
        case group = "group"
    }
}

/// `Input` in the frame contract.
public struct GpuFrameInput: Decodable, Sendable {
    public let value: String
    public let placeholder: String
    public let secure: Bool
    public let keyboard: String
    public let autoFocus: Bool
    public let submitOnEnter: Bool
    public let enabled: Bool
    public let onInput: UInt64?
    public let onSubmit: UInt64?
    public let onPaste: UInt64?
    public let maxLength: UInt32?
    public let autoComplete: String?
    public let enterKeyHint: String?
    public let autoCapitalize: String?
    public let spellCheck: Bool?
    public let min: GpuJSON?
    public let max: GpuJSON?
    public let step: Double?
    public let readOnly: Bool?
    public let picker: String?
    public let edit: GpuFrameEdit?
    public let editToken: UInt64?
    public let geometry: GpuFrameInputGeometry?
    public let scrollOffset: [Float]
    public let ime: GpuFrameIme
    public let raiseKeyboard: Bool

    enum CodingKeys: String, CodingKey {
        case value = "value"
        case placeholder = "placeholder"
        case secure = "secure"
        case keyboard = "keyboard"
        case autoFocus = "autoFocus"
        case submitOnEnter = "submitOnEnter"
        case enabled = "enabled"
        case onInput = "onInput"
        case onSubmit = "onSubmit"
        case onPaste = "onPaste"
        case maxLength = "maxLength"
        case autoComplete = "autoComplete"
        case enterKeyHint = "enterKeyHint"
        case autoCapitalize = "autoCapitalize"
        case spellCheck = "spellCheck"
        case min = "min"
        case max = "max"
        case step = "step"
        case readOnly = "readOnly"
        case picker = "picker"
        case edit = "edit"
        case editToken = "editToken"
        case geometry = "geometry"
        case scrollOffset = "scrollOffset"
        case ime = "ime"
        case raiseKeyboard = "raiseKeyboard"
    }
}

/// `Edit` in the frame contract.
public struct GpuFrameEdit: Decodable, Sendable {
    public let text: String
    public let selection: [UInt32]
    public let composition: [UInt32]?
    public let focused: Bool
    public let canUndo: Bool
    public let canRedo: Bool
    public let canCopy: Bool?
    public let canCut: Bool?

    enum CodingKeys: String, CodingKey {
        case text = "text"
        case selection = "selection"
        case composition = "composition"
        case focused = "focused"
        case canUndo = "canUndo"
        case canRedo = "canRedo"
        case canCopy = "canCopy"
        case canCut = "canCut"
    }
}

/// `Ime` in the frame contract.
public struct GpuFrameIme: Decodable, Sendable {
    public let keyboard: String
    public let secure: Bool
    public let multiline: Bool
    public let capitalize: String
    public let suggestions: Bool
    public let returnKey: String
    public let returnInsertsNewline: Bool
    public let hideOnSubmit: Bool
    public let picker: String?
    public let autoComplete: String?
    public let maxLength: UInt32?

    enum CodingKeys: String, CodingKey {
        case keyboard = "keyboard"
        case secure = "secure"
        case multiline = "multiline"
        case capitalize = "capitalize"
        case suggestions = "suggestions"
        case returnKey = "returnKey"
        case returnInsertsNewline = "returnInsertsNewline"
        case hideOnSubmit = "hideOnSubmit"
        case picker = "picker"
        case autoComplete = "autoComplete"
        case maxLength = "maxLength"
    }
}

/// `SemanticNode` in the frame contract.
public struct GpuFrameSemanticNode: Decodable, Sendable {
    public let id: UInt32
    public let index: UInt64
    public let role: String
    public let name: String
    public let text: String
    public let testId: String
    public let bounds: [Float]
    public let visible: Bool
    public let enabled: Bool
    public let focusable: Bool
    public let clickable: Bool
    public let focused: Bool
    public let checked: Bool?
    public let mixed: Bool?
    public let scrollable: Bool
    public let range: GpuFrameSemanticRange?
    public let textField: GpuFrameTextField?
    public let parent: UInt32?
    public let children: [UInt32]
    public let position: [UInt64]?
    public let actions: [GpuFrameSemanticAction]
    public let headingLevel: UInt8?
    public let level: UInt8?
    public let current: String?
    public let liveRegion: String?
    public let textSelection: [UInt32]?
    public let pressed: Bool?
    public let selected: Bool?
    public let expanded: Bool?
    public let busy: Bool?
    public let value: String?
    public let scroll: GpuFrameScrollPosition?
    public let description: String?
    public let invalid: Bool?
    public let required: Bool?
    public let controls: [UInt32]?
    public let autocomplete: String?
    public let sort: String?
    public let readOnly: Bool?

    enum CodingKeys: String, CodingKey {
        case id = "id"
        case index = "index"
        case role = "role"
        case name = "name"
        case text = "text"
        case testId = "testId"
        case bounds = "bounds"
        case visible = "visible"
        case enabled = "enabled"
        case focusable = "focusable"
        case clickable = "clickable"
        case focused = "focused"
        case checked = "checked"
        case mixed = "mixed"
        case scrollable = "scrollable"
        case range = "range"
        case textField = "textField"
        case parent = "parent"
        case children = "children"
        case position = "position"
        case actions = "actions"
        case headingLevel = "headingLevel"
        case level = "level"
        case current = "current"
        case liveRegion = "liveRegion"
        case textSelection = "textSelection"
        case pressed = "pressed"
        case selected = "selected"
        case expanded = "expanded"
        case busy = "busy"
        case value = "value"
        case scroll = "scroll"
        case description = "description"
        case invalid = "invalid"
        case required = "required"
        case controls = "controls"
        case autocomplete = "autocomplete"
        case sort = "sort"
        case readOnly = "readOnly"
    }
}

/// `SemanticRange` in the frame contract.
public struct GpuFrameSemanticRange: Decodable, Sendable {
    public let min: Double
    public let max: Double
    public let value: Double

    enum CodingKeys: String, CodingKey {
        case min = "min"
        case max = "max"
        case value = "value"
    }
}

/// `TextField` in the frame contract.
public struct GpuFrameTextField: Decodable, Sendable {
    public let text: String
    public let hint: String
    public let secure: Bool
    public let multiline: Bool
    public let selection: [UInt32]?

    enum CodingKeys: String, CodingKey {
        case text = "text"
        case hint = "hint"
        case secure = "secure"
        case multiline = "multiline"
        case selection = "selection"
    }
}

/// `ScrollPosition` in the frame contract.
public struct GpuFrameScrollPosition: Decodable, Sendable {
    public let offset: Float
    public let maxOffset: Float
    public let horizontal: Bool

    enum CodingKeys: String, CodingKey {
        case offset = "offset"
        case maxOffset = "maxOffset"
        case horizontal = "horizontal"
    }
}

/// `SemanticAction` in the frame contract.
public struct GpuFrameSemanticAction: Decodable, Sendable {
    public let kind: String
    public let index: UInt64?
    public let label: String?

    enum CodingKeys: String, CodingKey {
        case kind = "kind"
        case index = "index"
        case label = "label"
    }
}

/// `AutomationRequest` in the frame contract.
public struct GpuFrameAutomationRequest: Decodable, Sendable {
    public let op: String
    public let css: String?
    public let index: UInt64?
    public let all: Bool?
    public let maxText: UInt64?
    public let action: GpuFrameAutomationAction?
    public let windowMs: UInt64?
    public let on: Bool?
    public let name: String?
    public let args: GpuJSON?
    public let call: UInt64?

    enum CodingKeys: String, CodingKey {
        case op = "op"
        case css = "css"
        case index = "index"
        case all = "all"
        case maxText = "maxText"
        case action = "action"
        case windowMs = "windowMs"
        case on = "on"
        case name = "name"
        case args = "args"
        case call = "call"
    }
}

/// `InputRequest` in the frame contract.
public struct GpuFrameInputRequest: Decodable, Sendable {
    public let op: String
    public let identity: String?
    public let generation: UInt64?
    public let token: UInt64?
    public let point: [Float]?
    public let edge: [Int64]?
    public let word: Bool?
    public let edits: [GpuFrameInputEdit]?
    public let submit: Bool?
    public let text: String?
    public let html: String?
    public let plain: Bool?
    public let files: [GpuFrameHostFile]?
    public let omitted: [String]?

    enum CodingKeys: String, CodingKey {
        case op = "op"
        case identity = "identity"
        case generation = "generation"
        case token = "token"
        case point = "point"
        case edge = "edge"
        case word = "word"
        case edits = "edits"
        case submit = "submit"
        case text = "text"
        case html = "html"
        case plain = "plain"
        case files = "files"
        case omitted = "omitted"
    }
}

/// `HostFile` in the frame contract.
public struct GpuFrameHostFile: Codable, Sendable {
    public let path: String
    public let type: String
    public let name: String?
    public let size: UInt64

    enum CodingKeys: String, CodingKey {
        case path = "path"
        case type = "type"
        case name = "name"
        case size = "size"
    }
}

/// `FileDrop` in the frame contract.
public struct GpuFrameFileDrop: Codable, Sendable {
    public let files: [GpuFrameHostFile]
    public let omitted: [String]?

    enum CodingKeys: String, CodingKey {
        case files = "files"
        case omitted = "omitted"
    }
}

/// `InputEdit` in the frame contract.
public struct GpuFrameInputEdit: Decodable, Sendable {
    public let op: String
    public let anchor: UInt32?
    public let focus: UInt32?
    public let start: UInt32?
    public let end: UInt32?
    public let text: String?
    public let cursor: Int64?
    public let composing: Bool?
    public let unit: String?
    public let toward: String?
    public let act: String?
    public let before: UInt32?
    public let after: UInt32?
    public let codePoints: Bool?

    enum CodingKeys: String, CodingKey {
        case op = "op"
        case anchor = "anchor"
        case focus = "focus"
        case start = "start"
        case end = "end"
        case text = "text"
        case cursor = "cursor"
        case composing = "composing"
        case unit = "unit"
        case toward = "toward"
        case act = "act"
        case before = "before"
        case after = "after"
        case codePoints = "codePoints"
    }
}

/// `AutomationCall` in the frame contract.
public struct GpuFrameAutomationCall: Decodable, Sendable {
    public let call: UInt64

    enum CodingKeys: String, CodingKey {
        case call = "call"
    }
}

/// `AutomationResult` in the frame contract.
public struct GpuFrameAutomationResult: Decodable, Sendable {
    public let done: Bool
    public let value: GpuJSON?

    enum CodingKeys: String, CodingKey {
        case done = "done"
        case value = "value"
    }
}

/// `AutomationAction` in the frame contract.
public struct GpuFrameAutomationAction: Decodable, Sendable {
    public let kind: String
    public let force: Bool?
    public let text: String?
    public let key: String?
    public let value: String?
    public let name: String?

    enum CodingKeys: String, CodingKey {
        case kind = "kind"
        case force = "force"
        case text = "text"
        case key = "key"
        case value = "value"
        case name = "name"
    }
}

/// `AutomationElement` in the frame contract.
public struct GpuFrameAutomationElement: Decodable, Sendable {
    public let exists: Bool
    public let renderer: String
    public let ref: String?
    public let index: UInt64
    public let count: UInt64
    public let tag: String?
    public let type: String?
    public let id: String?
    public let name: String?
    public let role: String?
    public let ariaLabel: String?
    public let description: String?
    public let placeholder: String?
    public let visible: Bool
    public let inViewport: Bool
    public let enabled: Bool
    public let editable: Bool
    public let focused: Bool?
    public let checked: Bool?
    public let pressed: Bool?
    public let selected: Bool?
    public let expanded: Bool?
    public let busy: Bool?
    public let text: String?
    public let textTruncated: Bool?
    public let value: String?
    public let valueTruncated: Bool?
    public let rect: GpuFrameAutomationRect?
    public let visibleRect: GpuFrameAutomationArea?
    public let targetRect: GpuFrameAutomationArea?
    public let selection: [UInt32]?
    public let attributes: GpuJSON?
    public let resolvedStyle: GpuFrameAutomationResolvedStyle?
    public let opacity: Float?
    public let sticky: GpuFrameAutomationSticky?

    enum CodingKeys: String, CodingKey {
        case exists = "exists"
        case renderer = "renderer"
        case ref = "ref"
        case index = "index"
        case count = "count"
        case tag = "tag"
        case type = "type"
        case id = "id"
        case name = "name"
        case role = "role"
        case ariaLabel = "ariaLabel"
        case description = "description"
        case placeholder = "placeholder"
        case visible = "visible"
        case inViewport = "inViewport"
        case enabled = "enabled"
        case editable = "editable"
        case focused = "focused"
        case checked = "checked"
        case pressed = "pressed"
        case selected = "selected"
        case expanded = "expanded"
        case busy = "busy"
        case text = "text"
        case textTruncated = "textTruncated"
        case value = "value"
        case valueTruncated = "valueTruncated"
        case rect = "rect"
        case visibleRect = "visibleRect"
        case targetRect = "targetRect"
        case selection = "selection"
        case attributes = "attributes"
        case resolvedStyle = "resolvedStyle"
        case opacity = "opacity"
        case sticky = "sticky"
    }
}

/// `AutomationSticky` in the frame contract.
public struct GpuFrameAutomationSticky: Decodable, Sendable {
    public let x: String?
    public let y: String?

    enum CodingKeys: String, CodingKey {
        case x = "x"
        case y = "y"
    }
}

/// `AutomationQueryAll` in the frame contract.
public struct GpuFrameAutomationQueryAll: Decodable, Sendable {
    public let count: UInt64
    public let renderer: String
    public let items: [GpuFrameAutomationElement]

    enum CodingKeys: String, CodingKey {
        case count = "count"
        case renderer = "renderer"
        case items = "items"
    }
}

/// `AutomationFrame` in the frame contract.
public struct GpuFrameAutomationFrame: Decodable, Sendable {
    public let renderer: String
    public let page: String
    public let commit: UInt64
    public let firstPresentAt: UInt64?
    public let firstPresentEpochMs: UInt64?
    public let lastPresentAt: UInt64?
    public let lastPresentEpochMs: UInt64?
    public let frames: UInt64
    public let owed: Bool
    public let workerQueueUs: GpuFrameQueueTimes
    public let evalMs: GpuFrameEvalTimes
    public let imageCacheBytes: UInt64
    public let imageCacheEntries: UInt64
    public let imageBitmapBytes: UInt64
    public let animationFrames: UInt64
    public let frameCallbacks: UInt64
    public let wakeups: UInt64
    /// Raw: the reveal watchdog's diagnostics; no adapter reads it.
    public let reveal: GpuJSON
    public let hud: Bool
    public let nodes: UInt64?
    public let pacing: GpuFrameFramePacing
    public let composite: GpuFrameCompositeStats?
    public let backdropCache: GpuFrameBackdropCacheStats?
    public let held: UInt64
    public let failure: String?
    public let stalled: Bool
    public let budget: GpuFrameFrameBudget
    public let chromeSnapshot: UInt64
    /// Raw: a list of composite draw records when the frame composites, else per-pass timing pairs in µs; renderer diagnostics no adapter reads.
    public let passes: GpuJSON?
    public let pointer: String?
    public let presentUs: [UInt64]?
    public let profile: String
    public let stagesMs: GpuFrameStageMedians?
    public let transition: GpuFrameTransitionMetrics?
    /// Raw: the GPU video players' diagnostics (first-frame phases, rebinds, quality switches); its shape follows the video renderer, and no adapter reads it.
    public let video: GpuJSON?
    public let audio: GpuJSON?
    public let webgpu: GpuFrameWebGpuStats?
    public let content: GpuFrameAutomationContent?
    public let glass: GpuFrameGlassDrawn?

    enum CodingKeys: String, CodingKey {
        case renderer = "renderer"
        case page = "page"
        case commit = "commit"
        case firstPresentAt = "firstPresentAt"
        case firstPresentEpochMs = "firstPresentEpochMs"
        case lastPresentAt = "lastPresentAt"
        case lastPresentEpochMs = "lastPresentEpochMs"
        case frames = "frames"
        case owed = "owed"
        case workerQueueUs = "workerQueueUs"
        case evalMs = "evalMs"
        case imageCacheBytes = "imageCacheBytes"
        case imageCacheEntries = "imageCacheEntries"
        case imageBitmapBytes = "imageBitmapBytes"
        case animationFrames = "animationFrames"
        case frameCallbacks = "frameCallbacks"
        case wakeups = "wakeups"
        case reveal = "reveal"
        case hud = "hud"
        case nodes = "nodes"
        case pacing = "pacing"
        case composite = "composite"
        case backdropCache = "backdropCache"
        case held = "held"
        case failure = "failure"
        case stalled = "stalled"
        case budget = "budget"
        case chromeSnapshot = "chromeSnapshot"
        case passes = "passes"
        case pointer = "pointer"
        case presentUs = "presentUs"
        case profile = "profile"
        case stagesMs = "stagesMs"
        case transition = "transition"
        case video = "video"
        case audio = "audio"
        case webgpu = "webgpu"
        case content = "content"
        case glass = "glass"
    }
}

/// `WebGpuStats` in the frame contract.
public struct GpuFrameWebGpuStats: Decodable, Sendable {
    public let devices: UInt64
    public let allocatedBytes: UInt64
    public let lostTotal: UInt64
    public let canvases: [GpuFrameWebGpuCanvasStats]

    enum CodingKeys: String, CodingKey {
        case devices = "devices"
        case allocatedBytes = "allocatedBytes"
        case lostTotal = "lostTotal"
        case canvases = "canvases"
    }
}

/// `WebGpuCanvasStats` in the frame contract.
public struct GpuFrameWebGpuCanvasStats: Decodable, Sendable {
    public let name: String?
    public let frames: UInt64

    enum CodingKeys: String, CodingKey {
        case name = "name"
        case frames = "frames"
    }
}

/// `AutomationContent` in the frame contract.
public struct GpuFrameAutomationContent: Decodable, Sendable {
    public let area: GpuFrameAutomationArea
    public let canvas: String

    enum CodingKeys: String, CodingKey {
        case area = "area"
        case canvas = "canvas"
    }
}

/// `FrameBudget` in the frame contract.
public struct GpuFrameFrameBudget: Decodable, Sendable {
    public let overruns: UInt64

    enum CodingKeys: String, CodingKey {
        case overruns = "overruns"
    }
}

/// `RevisionCosts` in the frame contract.
public struct GpuFrameRevisionCosts: Decodable, Sendable {
    public let changed: GpuFrameRevisionGroup
    public let repeated: GpuFrameRevisionGroup

    enum CodingKeys: String, CodingKey {
        case changed = "changed"
        case repeated = "repeated"
    }
}

/// `RevisionGroup` in the frame contract.
public struct GpuFrameRevisionGroup: Decodable, Sendable {
    public let frames: UInt64
    public let workerP95: Double?

    enum CodingKeys: String, CodingKey {
        case frames = "frames"
        case workerP95 = "workerP95"
    }
}

/// `StageMedians` in the frame contract.
public struct GpuFrameStageMedians: Decodable, Sendable {
    public let frames: UInt64
    public let total: Double
    public let view: Double
    public let viewEval: Double
    public let viewTransfer: Double?
    public let viewDecode: Double?
    public let byRevision: GpuFrameRevisionCosts?
    public let layout: Double
    public let text: Double
    public let compose: Double
    public let build: Double
    public let viewPasses: UInt64
    public let layoutPasses: UInt64
    public let queue: Double
    public let worker: Double
    public let wait: Double
    public let main: Double
    public let gpuScene: Double
    public let gpuEncode: Double
    public let gpuSubmit: Double
    public let gpuPresent: Double
    public let mainWork: Double
    public let viewPhases: GpuFramePhaseMedians?

    enum CodingKeys: String, CodingKey {
        case frames = "frames"
        case total = "total"
        case view = "view"
        case viewEval = "viewEval"
        case viewTransfer = "viewTransfer"
        case viewDecode = "viewDecode"
        case byRevision = "byRevision"
        case layout = "layout"
        case text = "text"
        case compose = "compose"
        case build = "build"
        case viewPasses = "viewPasses"
        case layoutPasses = "layoutPasses"
        case queue = "queue"
        case worker = "worker"
        case wait = "wait"
        case main = "main"
        case gpuScene = "gpuScene"
        case gpuEncode = "gpuEncode"
        case gpuSubmit = "gpuSubmit"
        case gpuPresent = "gpuPresent"
        case mainWork = "mainWork"
        case viewPhases = "viewPhases"
    }
}

/// `PhaseMedians` in the frame contract.
public struct GpuFramePhaseMedians: Decodable, Sendable {
    public let frames: UInt64
    public let eval: Double
    public let render: Double
    public let resolve: Double
    public let recall: Double
    public let rows: Double
    public let encode: Double
    public let vnodes: UInt64

    enum CodingKeys: String, CodingKey {
        case frames = "frames"
        case eval = "eval"
        case render = "render"
        case resolve = "resolve"
        case recall = "recall"
        case rows = "rows"
        case encode = "encode"
        case vnodes = "vnodes"
    }
}

/// `TransitionMetrics` in the frame contract.
public struct GpuFrameTransitionMetrics: Decodable, Sendable {
    public let kind: String
    public let durationMs: Double?
    public let frames: UInt64
    public let movingFrames: UInt64
    public let firstMoveMs: Double?
    public let atMs: UInt64?

    enum CodingKeys: String, CodingKey {
        case kind = "kind"
        case durationMs = "durationMs"
        case frames = "frames"
        case movingFrames = "movingFrames"
        case firstMoveMs = "firstMoveMs"
        case atMs = "atMs"
    }
}

/// `QueueTimes` in the frame contract.
public struct GpuFrameQueueTimes: Decodable, Sendable {
    public let last: UInt64
    public let p50: UInt64
    public let max: UInt64

    enum CodingKeys: String, CodingKey {
        case last = "last"
        case p50 = "p50"
        case max = "max"
    }
}

/// `CompositeStats` in the frame contract.
public struct GpuFrameCompositeStats: Decodable, Sendable {
    public let draws: UInt32
    public let drawPixels: UInt64
    public let contentSceneUs: UInt64
    public let compositeSceneUs: UInt64
    public let encodeUs: UInt64
    public let submitUs: UInt64
    public let submits: UInt32
    public let clears: UInt32
    public let copies: UInt32
    public let copyPixels: UInt64
    public let backdropHits: UInt32
    public let backdropMisses: UInt32
    public let capturePixels: UInt64
    public let filterPixels: UInt64
    public let flattened: UInt32

    enum CodingKeys: String, CodingKey {
        case draws = "draws"
        case drawPixels = "drawPixels"
        case contentSceneUs = "contentSceneUs"
        case compositeSceneUs = "compositeSceneUs"
        case encodeUs = "encodeUs"
        case submitUs = "submitUs"
        case submits = "submits"
        case clears = "clears"
        case copies = "copies"
        case copyPixels = "copyPixels"
        case backdropHits = "backdropHits"
        case backdropMisses = "backdropMisses"
        case capturePixels = "capturePixels"
        case filterPixels = "filterPixels"
        case flattened = "flattened"
    }
}

/// `BackdropCacheStats` in the frame contract.
public struct GpuFrameBackdropCacheStats: Decodable, Sendable {
    public let filtered: UInt64
    public let cached: UInt64
    public let cachedBytes: UInt64

    enum CodingKeys: String, CodingKey {
        case filtered = "filtered"
        case cached = "cached"
        case cachedBytes = "cachedBytes"
    }
}

/// `EvalTimes` in the frame contract.
public struct GpuFrameEvalTimes: Decodable, Sendable {
    public let last: Double
    public let max: Double

    enum CodingKeys: String, CodingKey {
        case last = "last"
        case max = "max"
    }
}

/// `FramePacing` in the frame contract.
public struct GpuFrameFramePacing: Decodable, Sendable {
    public let windowMs: UInt64
    public let frames: UInt64
    public let samples: UInt64
    public let refreshMs: Double?
    public let frameTimeMs: GpuFramePercentiles?
    public let fps: Double?
    public let dropped: UInt64
    public let jank: UInt64
    public let late: UInt64
    public let cpuMs: GpuFramePercentiles?
    public let queueMs: GpuFramePercentiles?
    public let gpuMs: GpuFramePercentiles?
    public let inputToPresent: GpuFrameInputLatency
    public let firstPresentMs: Double?
    public let firstPresentReason: String?
    public let reveals: UInt64
    public let revealMs: GpuFramePercentiles?
    public let overruns: UInt64

    enum CodingKeys: String, CodingKey {
        case windowMs = "windowMs"
        case frames = "frames"
        case samples = "samples"
        case refreshMs = "refreshMs"
        case frameTimeMs = "frameTimeMs"
        case fps = "fps"
        case dropped = "dropped"
        case jank = "jank"
        case late = "late"
        case cpuMs = "cpuMs"
        case queueMs = "queueMs"
        case gpuMs = "gpuMs"
        case inputToPresent = "inputToPresent"
        case firstPresentMs = "firstPresentMs"
        case firstPresentReason = "firstPresentReason"
        case reveals = "reveals"
        case revealMs = "revealMs"
        case overruns = "overruns"
    }
}

/// `Percentiles` in the frame contract.
public struct GpuFramePercentiles: Decodable, Sendable {
    public let p50: Double
    public let p95: Double
    public let p99: Double
    public let max: Double

    enum CodingKeys: String, CodingKey {
        case p50 = "p50"
        case p95 = "p95"
        case p99 = "p99"
        case max = "max"
    }
}

/// `InputLatency` in the frame contract.
public struct GpuFrameInputLatency: Decodable, Sendable {
    public let count: UInt64
    public let lastMs: Double?
    public let ms: GpuFramePercentiles?

    enum CodingKeys: String, CodingKey {
        case count = "count"
        case lastMs = "lastMs"
        case ms = "ms"
    }
}

/// `AutomationArea` in the frame contract.
public struct GpuFrameAutomationArea: Decodable, Sendable {
    public let left: Float
    public let top: Float
    public let width: Float
    public let height: Float

    enum CodingKeys: String, CodingKey {
        case left = "left"
        case top = "top"
        case width = "width"
        case height = "height"
    }
}

/// `AutomationResolvedStyle` in the frame contract.
public struct GpuFrameAutomationResolvedStyle: Decodable, Sendable {
    public let radius: Float
    public let radii: [[Float]]?
    public let backgroundColor: String?
    public let color: String?
    public let borderColor: String?
    public let opacity: Float?
    public let fontSize: Float?
    public let fontWeight: Float?
    public let fontFamily: String?

    enum CodingKeys: String, CodingKey {
        case radius = "radius"
        case radii = "radii"
        case backgroundColor = "backgroundColor"
        case color = "color"
        case borderColor = "borderColor"
        case opacity = "opacity"
        case fontSize = "fontSize"
        case fontWeight = "fontWeight"
        case fontFamily = "fontFamily"
    }
}

/// `AutomationRect` in the frame contract.
public struct GpuFrameAutomationRect: Decodable, Sendable {
    public let left: Float
    public let top: Float
    public let width: Float
    public let height: Float
    public let right: Float
    public let bottom: Float
    public let centerX: Float
    public let centerY: Float
    public let viewportWidth: Float
    public let viewportHeight: Float

    enum CodingKeys: String, CodingKey {
        case left = "left"
        case top = "top"
        case width = "width"
        case height = "height"
        case right = "right"
        case bottom = "bottom"
        case centerX = "centerX"
        case centerY = "centerY"
        case viewportWidth = "viewportWidth"
        case viewportHeight = "viewportHeight"
    }
}

/// `AutomationTree` in the frame contract.
public struct GpuFrameAutomationTree: Decodable, Sendable {
    public let renderer: String
    public let nodes: [GpuFrameAutomationTreeNode]

    enum CodingKeys: String, CodingKey {
        case renderer = "renderer"
        case nodes = "nodes"
    }
}

/// `AutomationTreeNode` in the frame contract.
public struct GpuFrameAutomationTreeNode: Decodable, Sendable {
    public let role: String
    public let name: String
    public let ref: String
    public let testId: String?
    public let bounds: [Float]
    public let disabled: Bool?
    public let focused: Bool?
    public let offscreen: Bool?
    public let checked: Bool?
    public let mixed: Bool?
    public let pressed: Bool?
    public let selected: Bool?
    public let expanded: Bool?
    public let busy: Bool?
    public let invalid: Bool?
    public let required: Bool?
    public let description: String?
    public let controls: [String]?
    public let autocomplete: String?
    public let inputmode: String?
    public let level: UInt8?
    public let value: GpuJSON?
    public let scroll: [Float]?
    public let children: [GpuFrameAutomationTreeNode]?

    enum CodingKeys: String, CodingKey {
        case role = "role"
        case name = "name"
        case ref = "ref"
        case testId = "testId"
        case bounds = "bounds"
        case disabled = "disabled"
        case focused = "focused"
        case offscreen = "offscreen"
        case checked = "checked"
        case mixed = "mixed"
        case pressed = "pressed"
        case selected = "selected"
        case expanded = "expanded"
        case busy = "busy"
        case invalid = "invalid"
        case required = "required"
        case description = "description"
        case controls = "controls"
        case autocomplete = "autocomplete"
        case inputmode = "inputmode"
        case level = "level"
        case value = "value"
        case scroll = "scroll"
        case children = "children"
    }
}

/// `InputReply` in the frame contract.
public struct GpuFrameInputReply: Decodable, Sendable {
    public let token: UInt64?
    public let state: GpuFrameEditorState?
    public let needsViewRender: Bool?
    public let movedTo: String?
    public let hideOnSubmit: Bool?
    public let selection: [UInt32]?

    enum CodingKeys: String, CodingKey {
        case token = "token"
        case state = "state"
        case needsViewRender = "needsViewRender"
        case movedTo = "movedTo"
        case hideOnSubmit = "hideOnSubmit"
        case selection = "selection"
    }
}

/// `EditorState` in the frame contract.
public struct GpuFrameEditorState: Decodable, Sendable {
    public let text: String
    public let selection: [UInt32]
    public let composition: [UInt32]?
    public let focused: Bool
    public let canUndo: Bool
    public let canRedo: Bool
    public let canCopy: Bool?
    public let canCut: Bool?

    enum CodingKeys: String, CodingKey {
        case text = "text"
        case selection = "selection"
        case composition = "composition"
        case focused = "focused"
        case canUndo = "canUndo"
        case canRedo = "canRedo"
        case canCopy = "canCopy"
        case canCut = "canCut"
    }
}

/// `CopyReply` in the frame contract.
public struct GpuFrameCopyReply: Decodable, Sendable {
    public let text: String?

    enum CodingKeys: String, CodingKey {
        case text = "text"
    }
}

/// `SemanticRoots` in the frame contract.
public struct GpuFrameSemanticRoots: Decodable, Sendable {
    public let roots: [UInt32]
    public let inputFocus: UInt32?
    public let accessibilityFocus: UInt32?

    enum CodingKeys: String, CodingKey {
        case roots = "roots"
        case inputFocus = "inputFocus"
        case accessibilityFocus = "accessibilityFocus"
    }
}

/// `TextMenu` in the frame contract.
public struct GpuFrameTextMenu: Decodable, Sendable {
    public let target: GpuFrameTextMenuTarget
    public let anchor: [Float]
    public let actions: [String]

    enum CodingKeys: String, CodingKey {
        case target = "target"
        case anchor = "anchor"
        case actions = "actions"
    }
}

/// `TextMenuTarget` in the frame contract.
public struct GpuFrameTextMenuTarget: Decodable, Sendable {
    public let kind: String
    public let identity: String?

    enum CodingKeys: String, CodingKey {
        case kind = "kind"
        case identity = "identity"
    }
}

/// `GlassDrawn` in the frame contract.
public struct GpuFrameGlassDrawn: Decodable, Sendable {
    public let page: String?
    public let bar: String?
    public let solidBy: String?

    enum CodingKeys: String, CodingKey {
        case page = "page"
        case bar = "bar"
        case solidBy = "solidBy"
    }
}

/// The core's editor limits and JSON frame safe-integer bounds; an input mirror holds itself to them, since a rejected edit fails the session.
public enum GpuFrameInputLimits {
    public static let maxSafeInteger: UInt64 = 9_007_199_254_740_991
    public static let minSafeInteger: Int64 = -9_007_199_254_740_991
    public static let editorTextBytes = 65536
    public static let inputRequestBytes = 524288
    public static let inputBatchEdits = 64
    public static let clipboardItems = 128
    public static let clipboardBytes = 2097152
    public static let pasteRequestBytes = 6291456
    public static let transferFiles = 64
}

/// A JSON key named at run time, for request encoders.
public struct GpuFrameKey: CodingKey {
    public let stringValue: String
    public var intValue: Int? { nil }
    public init(_ string: String) { stringValue = string }
    public init?(stringValue: String) { self.stringValue = stringValue }
    public init?(intValue: Int) { nil }
}

/// A `InputRequest` the platform sends to the core.
public enum GpuFrameInputRequestMessage: Encodable, Sendable {
    case dragHitTest(identity: String, generation: UInt64, token: UInt64, point: [Float], edge: [Int64])
    case hitTest(identity: String, generation: UInt64, point: [Float], word: Bool)
    case focus(identity: String, generation: UInt64)
    case query(identity: String, token: UInt64)
    case blur(identity: String, token: UInt64)
    case edit(identity: String, token: UInt64, edits: [GpuFrameInputEditMessage], submit: Bool)
    case paste(identity: String, token: UInt64, text: String, html: String?, plain: Bool, files: [GpuFrameHostFile]?, omitted: [String]?)

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: GpuFrameKey.self)
        switch self {
        case .dragHitTest(let identity, let generation, let token, let point, let edge):
            try container.encode("dragHitTest", forKey: GpuFrameKey("op"))
            guard generation <= GpuFrameInputLimits.maxSafeInteger else { throw EncodingError.invalidValue(generation, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "generation exceeds IEEE-754 safe integer range")) }
            guard token <= GpuFrameInputLimits.maxSafeInteger else { throw EncodingError.invalidValue(token, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "token exceeds IEEE-754 safe integer range")) }
            if let v = edge.first(where: { ($0 < GpuFrameInputLimits.minSafeInteger || $0 > Int64(GpuFrameInputLimits.maxSafeInteger)) }) { throw EncodingError.invalidValue(v, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "edge exceeds IEEE-754 safe integer range")) }
            try container.encode(identity, forKey: GpuFrameKey("identity"))
            try container.encode(generation, forKey: GpuFrameKey("generation"))
            try container.encode(token, forKey: GpuFrameKey("token"))
            try container.encode(point, forKey: GpuFrameKey("point"))
            try container.encode(edge, forKey: GpuFrameKey("edge"))
        case .hitTest(let identity, let generation, let point, let word):
            try container.encode("hitTest", forKey: GpuFrameKey("op"))
            guard generation <= GpuFrameInputLimits.maxSafeInteger else { throw EncodingError.invalidValue(generation, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "generation exceeds IEEE-754 safe integer range")) }
            try container.encode(identity, forKey: GpuFrameKey("identity"))
            try container.encode(generation, forKey: GpuFrameKey("generation"))
            try container.encode(point, forKey: GpuFrameKey("point"))
            try container.encode(word, forKey: GpuFrameKey("word"))
        case .focus(let identity, let generation):
            try container.encode("focus", forKey: GpuFrameKey("op"))
            guard generation <= GpuFrameInputLimits.maxSafeInteger else { throw EncodingError.invalidValue(generation, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "generation exceeds IEEE-754 safe integer range")) }
            try container.encode(identity, forKey: GpuFrameKey("identity"))
            try container.encode(generation, forKey: GpuFrameKey("generation"))
        case .query(let identity, let token):
            try container.encode("query", forKey: GpuFrameKey("op"))
            guard token <= GpuFrameInputLimits.maxSafeInteger else { throw EncodingError.invalidValue(token, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "token exceeds IEEE-754 safe integer range")) }
            try container.encode(identity, forKey: GpuFrameKey("identity"))
            try container.encode(token, forKey: GpuFrameKey("token"))
        case .blur(let identity, let token):
            try container.encode("blur", forKey: GpuFrameKey("op"))
            guard token <= GpuFrameInputLimits.maxSafeInteger else { throw EncodingError.invalidValue(token, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "token exceeds IEEE-754 safe integer range")) }
            try container.encode(identity, forKey: GpuFrameKey("identity"))
            try container.encode(token, forKey: GpuFrameKey("token"))
        case .edit(let identity, let token, let edits, let submit):
            try container.encode("edit", forKey: GpuFrameKey("op"))
            guard token <= GpuFrameInputLimits.maxSafeInteger else { throw EncodingError.invalidValue(token, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "token exceeds IEEE-754 safe integer range")) }
            try container.encode(identity, forKey: GpuFrameKey("identity"))
            try container.encode(token, forKey: GpuFrameKey("token"))
            try container.encode(edits, forKey: GpuFrameKey("edits"))
            try container.encode(submit, forKey: GpuFrameKey("submit"))
        case .paste(let identity, let token, let text, let html, let plain, let files, let omitted):
            try container.encode("paste", forKey: GpuFrameKey("op"))
            guard token <= GpuFrameInputLimits.maxSafeInteger else { throw EncodingError.invalidValue(token, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "token exceeds IEEE-754 safe integer range")) }
            try container.encode(identity, forKey: GpuFrameKey("identity"))
            try container.encode(token, forKey: GpuFrameKey("token"))
            try container.encode(text, forKey: GpuFrameKey("text"))
            try container.encode(html, forKey: GpuFrameKey("html"))
            try container.encode(plain, forKey: GpuFrameKey("plain"))
            try container.encode(files, forKey: GpuFrameKey("files"))
            try container.encode(omitted, forKey: GpuFrameKey("omitted"))
        }
    }
}

/// A `InputEdit` the platform sends to the core.
public enum GpuFrameInputEditMessage: Encodable, Sendable {
    case selection(anchor: UInt32, focus: UInt32)
    case composition(start: UInt32, end: UInt32)
    case replace(text: String, cursor: Int64, composing: Bool)
    case move(unit: String, toward: String, act: String)
    case selectAll
    case finishComposition
    case returnKey
    case undo
    case redo
    case copy
    case cut
    case deleteSurrounding(before: UInt32, after: UInt32, codePoints: Bool)

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: GpuFrameKey.self)
        switch self {
        case .selection(let anchor, let focus):
            try container.encode("selection", forKey: GpuFrameKey("op"))
            try container.encode(anchor, forKey: GpuFrameKey("anchor"))
            try container.encode(focus, forKey: GpuFrameKey("focus"))
        case .composition(let start, let end):
            try container.encode("composition", forKey: GpuFrameKey("op"))
            try container.encode(start, forKey: GpuFrameKey("start"))
            try container.encode(end, forKey: GpuFrameKey("end"))
        case .replace(let text, let cursor, let composing):
            try container.encode("replace", forKey: GpuFrameKey("op"))
            guard cursor >= GpuFrameInputLimits.minSafeInteger && cursor <= Int64(GpuFrameInputLimits.maxSafeInteger) else { throw EncodingError.invalidValue(cursor, EncodingError.Context(codingPath: encoder.codingPath, debugDescription: "cursor exceeds IEEE-754 safe integer range")) }
            try container.encode(text, forKey: GpuFrameKey("text"))
            try container.encode(cursor, forKey: GpuFrameKey("cursor"))
            try container.encode(composing, forKey: GpuFrameKey("composing"))
        case .move(let unit, let toward, let act):
            try container.encode("move", forKey: GpuFrameKey("op"))
            try container.encode(unit, forKey: GpuFrameKey("unit"))
            try container.encode(toward, forKey: GpuFrameKey("toward"))
            try container.encode(act, forKey: GpuFrameKey("act"))
        case .selectAll:
            try container.encode("selectAll", forKey: GpuFrameKey("op"))
        case .finishComposition:
            try container.encode("finishComposition", forKey: GpuFrameKey("op"))
        case .returnKey:
            try container.encode("returnKey", forKey: GpuFrameKey("op"))
        case .undo:
            try container.encode("undo", forKey: GpuFrameKey("op"))
        case .redo:
            try container.encode("redo", forKey: GpuFrameKey("op"))
        case .copy:
            try container.encode("copy", forKey: GpuFrameKey("op"))
        case .cut:
            try container.encode("cut", forKey: GpuFrameKey("op"))
        case .deleteSurrounding(let before, let after, let codePoints):
            try container.encode("deleteSurrounding", forKey: GpuFrameKey("op"))
            try container.encode(before, forKey: GpuFrameKey("before"))
            try container.encode(after, forKey: GpuFrameKey("after"))
            try container.encode(codePoints, forKey: GpuFrameKey("codePoints"))
        }
    }
}
