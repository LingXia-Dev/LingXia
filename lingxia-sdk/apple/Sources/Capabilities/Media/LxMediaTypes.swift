import Foundation

// MARK: - Media preview player types

enum LxMediaObjectFit: String {
    case cover
    case contain
    case fill
    case fit
}

struct LxMediaPlayerConfig {
    var src: URL?
    var poster: URL?
    var autoplay: Bool?
    var loop: Bool?
    var controls: Bool?
    var showControlsOnInit: Bool?
    var objectFit: LxMediaObjectFit?
    var rotateDegrees: Int?

    init(
        src: URL? = nil,
        poster: URL? = nil,
        autoplay: Bool? = nil,
        loop: Bool? = nil,
        controls: Bool? = nil,
        showControlsOnInit: Bool? = nil,
        objectFit: LxMediaObjectFit? = nil,
        rotateDegrees: Int? = nil
    ) {
        self.src = src
        self.poster = poster
        self.autoplay = autoplay
        self.loop = loop
        self.controls = controls
        self.showControlsOnInit = showControlsOnInit
        self.objectFit = objectFit
        self.rotateDegrees = rotateDegrees
    }
}

enum LxMediaCommand {
    case play
    case pause
    case stop
}

enum LxMediaEvent {
    case play
    case playing
    case pause
    case stop
    case ended
    case waiting
    case seeked(time: Double)
    case timeUpdate(currentTime: Double, duration: Double)
    case loadedMetadata(width: Double, height: Double, duration: Double)
    case error(code: String, message: String)

    var name: String {
        switch self {
        case .play: return "play"
        case .playing: return "playing"
        case .pause: return "pause"
        case .stop: return "stop"
        case .ended: return "ended"
        case .waiting: return "waiting"
        case .seeked: return "seeked"
        case .timeUpdate: return "timeupdate"
        case .loadedMetadata: return "loadedmetadata"
        case .error: return "error"
        }
    }
}
