import Foundation
@preconcurrency import AVFoundation
import CLingXiaRustAPI
#if os(iOS)
import UIKit
#elseif os(macOS)
import CoreAudio
#endif

/// Native backend of the host audio coordinator. Rust decides focus, queue,
/// and state; this applies commands and reports what the platform did.
/// Everything runs on the main thread, in the order commands were sent.
enum LxAppAudio {
    private static let capEarpiece: UInt32 = 1
    private static let capProximity: UInt32 = 2

    nonisolated static func capabilities() -> UInt32 {
        #if os(iOS)
        // Earpiece and proximity sensor come with the phone form factor.
        var size = 0
        sysctlbyname("hw.machine", nil, &size, nil, 0)
        var machine = [CChar](repeating: 0, count: max(size, 1))
        sysctlbyname("hw.machine", &machine, &size, nil, 0)
        return String(cString: machine).hasPrefix("iPhone") ? capEarpiece | capProximity : 0
        #else
        return 0
        #endif
    }

    nonisolated static func attach(callback_id: UInt64) {
        onMain { AudioBackend.shared.attach(callback_id) }
    }

    nonisolated static func send(command_json: RustStr) {
        let json = command_json.toString()
        onMain { AudioBackend.shared.handle(json) }
    }
}

/// Run on the main actor: inline when already there (keeps command order),
/// otherwise queued behind earlier work.
private func onMain(_ block: @escaping @MainActor @Sendable () -> Void) {
    if Thread.isMainThread {
        MainActor.assumeIsolated(block)
    } else {
        DispatchQueue.main.async { MainActor.assumeIsolated(block) }
    }
}

private func milliseconds(_ time: CMTime) -> Int64? {
    guard time.isNumeric, !time.isIndefinite else { return nil }
    let seconds = CMTimeGetSeconds(time)
    return seconds.isFinite ? max(0, Int64(seconds * 1000)) : nil
}

private func cmTime(_ ms: Int64) -> CMTime {
    CMTime(value: ms, timescale: 1000)
}

@MainActor
private final class AudioBackend {
    static let shared = AudioBackend()

    private var callbackId: UInt64 = 0
    private var players: [UInt64: Player] = [:]
    private var sounds: [UInt64: SoundBank] = [:]
    private let session = Session()

    /// Commands sent while the audio system loads or the session activates, applied in order
    /// after: nothing plays before its session.
    private var held: [String]?

    func attach(_ id: UInt64) {
        callbackId = id
        #if os(macOS)
        // The first CoreAudio call loads the audio HAL, hundreds of ms at launch: it loads off
        // the main thread, and commands sent meanwhile wait for it.
        held = []
        DispatchQueue.global(qos: .utility).async {
            _ = MacOutput.defaultDevice()
            DispatchQueue.main.async { MainActor.assumeIsolated { AudioBackend.shared.loaded() } }
        }
        #else
        session.observeRoutes()
        #endif
    }

    private func loaded() {
        session.observeRoutes()
        resume()
    }

    private func resume() {
        let queued = held ?? []
        held = nil
        queued.forEach(handle)
    }

    func emit(_ event: [String: Any]) {
        guard callbackId != 0,
              let data = try? JSONSerialization.data(withJSONObject: event),
              let json = String(data: data, encoding: .utf8)
        else { return }
        _ = onCallback(callbackId, true, json)
    }

    func handle(_ json: String) {
        if held != nil {
            held?.append(json)
            return
        }
        guard let data = json.data(using: .utf8),
              let command = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let op = command["op"] as? String
        else {
            _ = LXLog.warn("audio command unreadable: \(json)", category: "Audio")
            return
        }
        let id = (command["id"] as? NSNumber)?.uint64Value ?? 0
        let number = { (key: String) in (command[key] as? NSNumber) }
        switch op {
        case "record.start": Microphone.shared.start(id)
        case "record.stop": Microphone.shared.stop(id)
        case "player.create":
            players[id]?.release()
            players[id] = Player(id: id, tickMs: number("tickMs")?.intValue ?? 250)
        case "player.load":
            players[id]?.load(
                req: number("req")?.uint64Value ?? 0,
                uri: command["uri"] as? String ?? "",
                headers: command["headers"] as? [String: String] ?? [:],
                startMs: number("startMs")?.int64Value ?? 0
            )
        case "player.play": players[id]?.play()
        case "player.pause": players[id]?.pause()
        case "player.seek":
            players[id]?.seek(req: number("req")?.uint64Value ?? 0, positionMs: number("positionMs")?.int64Value ?? 0)
        case "player.unload": players[id]?.unload()
        case "player.volume": players[id]?.setVolume(number("volume")?.floatValue ?? 1)
        case "player.rate": players[id]?.setRate(number("rate")?.floatValue ?? 1)
        case "player.dispose": players.removeValue(forKey: id)?.release()
        case "sound.load":
            sounds.removeValue(forKey: id)?.release()
            let bank = SoundBank(id: id)
            sounds[id] = bank
            bank.load(req: number("req")?.uint64Value ?? 0, path: command["path"] as? String ?? "")
        case "sound.play":
            sounds[id]?.play(
                voice: number("voice")?.uint64Value ?? 0,
                volume: number("volume")?.floatValue ?? 1,
                rate: number("rate")?.floatValue ?? 1,
                pan: number("pan")?.floatValue ?? 0,
                loop: command["loop"] as? Bool ?? false
            )
        case "sound.stop": sounds[id]?.stop(voice: number("voice")?.uint64Value ?? 0)
        case "sound.dispose": sounds.removeValue(forKey: id)?.release()
        case "session":
            let active = command["active"] as? Bool ?? false
            #if os(iOS)
            if active { held = [] }
            #endif
            session.apply(
                active: active,
                focus: command["focus"] as? String,
                obeySilentSwitch: command["obeySilentSwitch"] as? Bool ?? false,
                earpiece: (command["output"] as? String) == "earpiece",
                proximity: command["proximity"] as? Bool ?? false
            ) { AudioBackend.shared.resume() }
        default:
            _ = LXLog.warn("unknown audio op \(op)", category: "Audio")
        }
    }

    fileprivate func soundBanks() -> [SoundBank] {
        Array(sounds.values)
    }
}

// MARK: - Player

@MainActor
private final class Player {
    private let id: UInt64
    private let tickMs: Int
    private let player = AVPlayer()
    private var loadReq: UInt64?
    private var seekReq: UInt64?
    private var rate: Float = 1
    private var remote = false
    /// Play was asked for and not yet countermanded.
    private var wantsPlay = false
    private var reportedPlaying = false
    private var buffering = false
    private var ended = false
    private var itemStatus: NSKeyValueObservation?
    private var controlStatus: NSKeyValueObservation?
    private var itemObservers: [NSObjectProtocol] = []
    private var ticker: Timer?

    init(id: UInt64, tickMs: Int) {
        self.id = id
        self.tickMs = max(tickMs, 50)
        player.automaticallyWaitsToMinimizeStalling = true
        controlStatus = player.observe(\.timeControlStatus, options: [.new]) { [weak self] _, _ in
            onMain { self?.controlStatusChanged() }
        }
    }

    private func emit(_ name: String, _ fields: [String: Any] = [:]) {
        var event = fields
        event["event"] = name
        event["id"] = id
        AudioBackend.shared.emit(event)
    }

    private var positionMs: Int64 { milliseconds(player.currentTime()) ?? 0 }

    private var durationMs: Int64? {
        guard let item = player.currentItem, let ms = milliseconds(item.duration), ms > 0 else { return nil }
        return ms
    }

    func load(req: UInt64, uri: String, headers: [String: String], startMs: Int64) {
        detachItem()
        player.pause()
        loadReq = req
        let lower = uri.lowercased()
        remote = lower.hasPrefix("http://") || lower.hasPrefix("https://")
        let url: URL
        if remote {
            guard let parsed = URL(string: uri) else {
                fail(req: req, code: "invalid_source", message: "unparsable URL")
                return
            }
            url = parsed
        } else {
            guard FileManager.default.fileExists(atPath: uri) else {
                fail(req: req, code: "source_not_found", message: "no file at \(uri)")
                return
            }
            url = URL(fileURLWithPath: uri)
        }
        var options: [String: Any] = [:]
        if !headers.isEmpty {
            options["AVURLAssetHTTPHeaderFieldsKey"] = headers
        }
        let item = AVPlayerItem(asset: AVURLAsset(url: url, options: options))
        item.audioTimePitchAlgorithm = .spectral
        itemStatus = item.observe(\.status, options: [.new]) { [weak self] item, _ in
            onMain { self?.itemStatusChanged(item, req: req, startMs: startMs) }
        }
        let center = NotificationCenter.default
        itemObservers = [
            center.addObserver(forName: AVPlayerItem.didPlayToEndTimeNotification, object: item, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.didEnd() }
            },
            center.addObserver(forName: AVPlayerItem.failedToPlayToEndTimeNotification, object: item, queue: .main) { [weak self] note in
                let error = note.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? NSError
                MainActor.assumeIsolated { self?.playbackFailed(error) }
            },
        ]
        player.replaceCurrentItem(with: item)
    }

    private func itemStatusChanged(_ item: AVPlayerItem, req: UInt64, startMs: Int64) {
        guard item === player.currentItem, loadReq == req else { return }
        switch item.status {
        case .readyToPlay:
            if startMs > 0 {
                player.seek(to: cmTime(startMs), toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] _ in
                    onMain { self?.loaded(req: req) }
                }
            } else {
                loaded(req: req)
            }
        case .failed:
            let error = item.error as NSError?
            fail(req: req, code: errorCode(error), message: error?.localizedDescription ?? "load failed")
        default:
            break
        }
    }

    private func loaded(req: UInt64) {
        guard loadReq == req else { return }
        loadReq = nil
        emit("player.loaded", ["req": req, "durationMs": durationMs.map { $0 as Any } ?? NSNull()])
    }

    private func fail(req: UInt64?, code: String, message: String) {
        stopTicker()
        var fields: [String: Any] = ["code": code, "message": message]
        if let req { fields["req"] = req }
        loadReq = nil
        wantsPlay = false
        reportedPlaying = false
        emit("player.error", fields)
    }

    private func playbackFailed(_ error: NSError?) {
        fail(req: loadReq, code: errorCode(error), message: error?.localizedDescription ?? "playback failed")
    }

    func play() {
        wantsPlay = true
        ended = false
        player.rate = rate
    }

    func pause() {
        wantsPlay = false
        player.pause()
    }

    func seek(req: UInt64, positionMs target: Int64) {
        seekReq = req
        ended = false
        player.seek(to: cmTime(target), toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] _ in
            onMain {
                guard let self, self.seekReq == req else { return }
                self.seekReq = nil
                self.emit("player.seeked", ["req": req, "positionMs": self.positionMs])
            }
        }
    }

    func unload() {
        detachItem()
        player.pause()
        player.replaceCurrentItem(with: nil)
    }

    func setVolume(_ volume: Float) {
        player.volume = min(max(volume, 0), 1)
    }

    func setRate(_ value: Float) {
        rate = value
        if player.rate != 0 {
            player.rate = value
        }
    }

    func release() {
        unload()
        controlStatus?.invalidate()
        controlStatus = nil
    }

    /// Forget the current item without reporting the pause that follows.
    private func detachItem() {
        stopTicker()
        itemStatus?.invalidate()
        itemStatus = nil
        itemObservers.forEach(NotificationCenter.default.removeObserver)
        itemObservers = []
        loadReq = nil
        seekReq = nil
        wantsPlay = false
        reportedPlaying = false
        buffering = false
        ended = false
    }

    private func didEnd() {
        ended = true
        wantsPlay = false
        reportedPlaying = false
        stopTicker()
        emit("player.ended")
    }

    private func controlStatusChanged() {
        switch player.timeControlStatus {
        case .playing:
            if buffering {
                buffering = false
                emit("player.buffering", ["buffering": false])
            }
            if !reportedPlaying {
                reportedPlaying = true
                emit("player.playing", ["positionMs": positionMs])
            }
            startTicker()
        case .waitingToPlayAtSpecifiedRate:
            if wantsPlay && loadReq == nil && !buffering {
                buffering = true
                emit("player.buffering", ["buffering": true])
            }
        case .paused:
            stopTicker()
            let wasActive = reportedPlaying || wantsPlay
            reportedPlaying = false
            wantsPlay = false
            if buffering {
                buffering = false
                emit("player.buffering", ["buffering": false])
            }
            // Reaching the end pauses too, sometimes before the end
            // notification: that is `ended`, not a pause.
            if ended || atEnd() || !wasActive { return }
            emit("player.paused", ["positionMs": positionMs])
        @unknown default:
            break
        }
    }

    private func atEnd() -> Bool {
        guard let duration = durationMs else { return false }
        return positionMs >= duration - 50
    }

    private func startTicker() {
        guard ticker == nil else { return }
        let timer = Timer(timeInterval: Double(tickMs) / 1000, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.tick() }
        }
        RunLoop.main.add(timer, forMode: .common)
        ticker = timer
    }

    private func stopTicker() {
        ticker?.invalidate()
        ticker = nil
    }

    private func tick() {
        var fields: [String: Any] = ["positionMs": positionMs]
        if let item = player.currentItem {
            let now = player.currentTime()
            let buffered = item.loadedTimeRanges
                .map(\.timeRangeValue)
                .first { CMTimeRangeContainsTime($0, time: now) }
                .flatMap { milliseconds(CMTimeRangeGetEnd($0)) }
            if let buffered { fields["bufferedMs"] = buffered }
        }
        if let duration = durationMs { fields["durationMs"] = duration }
        emit("player.progress", fields)
    }

    private func errorCode(_ error: NSError?) -> String {
        var current = error
        while let e = current {
            switch e.domain {
            case NSURLErrorDomain:
                return e.code == NSURLErrorFileDoesNotExist ? "source_not_found" : "network"
            case "CoreMediaErrorDomain" where e.code == -12938:
                return "source_not_found" // HTTP 404
            case "CoreMediaErrorDomain" where e.code == -12660 || e.code == -12937:
                return "network" // HTTP 403 / other HTTP failure
            // Not recognized, failed to parse, decoder not found, unsupported.
            case AVFoundationErrorDomain where [-11828, -11829, -11833, -11821].contains(e.code):
                return "unsupported_format"
            default:
                break
            }
            current = e.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return remote ? "decode_failed" : "unsupported_format"
    }
}

// MARK: - Sounds

/// One engine mixes every voice of every sound.
@MainActor
private final class SoundEngine {
    static let shared = SoundEngine()
    let engine = AVAudioEngine()
    private var configObserver: NSObjectProtocol?

    private init() {
        configObserver = NotificationCenter.default.addObserver(
            forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main
        ) { _ in
            MainActor.assumeIsolated { SoundEngine.shared.reconfigured() }
        }
    }

    func running() -> AVAudioEngine? {
        _ = engine.mainMixerNode
        if !engine.isRunning {
            do {
                try engine.start()
            } catch {
                _ = LXLog.warn("audio engine failed to start", category: "Audio", error: error)
                return nil
            }
        }
        return engine
    }

    /// A route or sample-rate change stops the engine and drops every scheduled
    /// buffer: restart it and put the live voices back where they were.
    private func reconfigured() {
        let banks = AudioBackend.shared.soundBanks().filter { $0.hasVoices }
        guard !banks.isEmpty else { return }
        let suspended = banks.map { ($0, $0.suspendVoices()) }
        guard running() != nil else {
            banks.forEach { $0.endAllVoices() }
            return
        }
        for (bank, positions) in suspended {
            bank.resumeVoices(positions)
        }
    }

    func stopIfIdle() {
        if engine.isRunning, !engine.attachedNodes.contains(where: { $0 is AVAudioPlayerNode }) {
            engine.stop()
        }
    }
}

private struct Voice {
    let node: AVAudioPlayerNode
    let speed: AVAudioUnitVarispeed
    let mixer: AVAudioMixerNode
    let loop: Bool
    /// Bumped on every reschedule so completions of a dropped schedule are ignored.
    var generation = 0
    /// Buffer frame the current schedule started from, and when it started.
    var startFrame: AVAudioFramePosition = 0
    var startedAt: TimeInterval = 0
}

@MainActor
private final class SoundBank {
    private let id: UInt64
    private var buffer: AVAudioPCMBuffer?
    private var voices: [UInt64: Voice] = [:]
    private var released = false

    init(id: UInt64) {
        self.id = id
    }

    var hasVoices: Bool { !voices.isEmpty }

    private func emit(_ name: String, _ fields: [String: Any]) {
        var event = fields
        event["event"] = name
        event["id"] = id
        AudioBackend.shared.emit(event)
    }

    func load(req: UInt64, path: String) {
        guard FileManager.default.fileExists(atPath: path) else {
            emit("sound.error", ["req": req, "code": "source_not_found", "message": "no file at \(path)"])
            return
        }
        struct DecodeError: Error, Sendable {
            let code: String
            let message: String
        }
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let outcome: Result<AVAudioPCMBuffer, DecodeError> = {
                do {
                    let file = try AVAudioFile(forReading: URL(fileURLWithPath: path))
                    guard file.length > 0, file.length <= Int64(UInt32.max),
                          let pcm = AVAudioPCMBuffer(
                              pcmFormat: file.processingFormat,
                              frameCapacity: AVAudioFrameCount(file.length)
                          )
                    else {
                        return .failure(DecodeError(code: "decode_failed", message: "empty or oversized audio file"))
                    }
                    try file.read(into: pcm)
                    guard pcm.frameLength > 0 else {
                        return .failure(DecodeError(code: "decode_failed", message: "empty audio file"))
                    }
                    return .success(pcm)
                } catch {
                    return .failure(DecodeError(code: "unsupported_format", message: error.localizedDescription))
                }
            }()
            onMain {
                guard let self, !self.released else { return }
                switch outcome {
                case .success(let pcm):
                    self.buffer = pcm
                    let durationMs = Int64(Double(pcm.frameLength) / pcm.format.sampleRate * 1000)
                    self.emit("sound.loaded", ["req": req, "durationMs": durationMs])
                case .failure(let error):
                    self.emit("sound.error", ["req": req, "code": error.code, "message": error.message])
                }
            }
        }
    }

    func play(voice: UInt64, volume: Float, rate: Float, pan: Float, loop: Bool) {
        guard let buffer, let engine = SoundEngine.shared.running() else {
            emit("sound.ended", ["voice": voice])
            return
        }
        let node = AVAudioPlayerNode()
        let speed = AVAudioUnitVarispeed()
        let mixer = AVAudioMixerNode()
        engine.attach(node)
        engine.attach(speed)
        engine.attach(mixer)
        engine.connect(node, to: speed, format: buffer.format)
        engine.connect(speed, to: mixer, format: buffer.format)
        engine.connect(mixer, to: engine.mainMixerNode, format: nil)
        speed.rate = min(max(rate, 0.5), 2)
        mixer.outputVolume = min(max(volume, 0), 1)
        mixer.pan = min(max(pan, -1), 1)
        voices[voice] = Voice(node: node, speed: speed, mixer: mixer, loop: loop)
        if schedule(voice, from: 0) {
            node.play()
        } else {
            end(voice)
        }
    }

    /// Schedule `voice` from buffer frame `start`; false when nothing is left to play.
    private func schedule(_ voice: UInt64, from start: AVAudioFramePosition) -> Bool {
        guard let buffer, var entry = voices[voice] else { return false }
        let total = AVAudioFramePosition(buffer.frameLength)
        let start = entry.loop ? start % max(total, 1) : start
        guard start < total else { return false }
        let done = Self.completion(self, voice: voice, generation: entry.generation)
        let head = start > 0 ? Self.slice(buffer, from: start) : nil
        if entry.loop {
            if let head { entry.node.scheduleBuffer(head, at: nil, options: [], completionHandler: nil) }
            entry.node.scheduleBuffer(buffer, at: nil, options: .loops, completionCallbackType: .dataPlayedBack, completionHandler: done)
        } else {
            entry.node.scheduleBuffer(head ?? buffer, at: nil, options: [], completionCallbackType: .dataPlayedBack, completionHandler: done)
        }
        entry.startFrame = head == nil ? 0 : start
        entry.startedAt = ProcessInfo.processInfo.systemUptime
        voices[voice] = entry
        return true
    }

    /// Built off the main actor: the engine calls it on its render thread.
    private nonisolated static func completion(
        _ bank: SoundBank, voice: UInt64, generation: Int
    ) -> AVAudioPlayerNodeCompletionHandler {
        { [weak bank] _ in
            guard let target = bank else { return }
            onMain { target.finished(voice: voice, generation: generation) }
        }
    }

    /// Frames from `start` to the end of `buffer`, for resuming mid-sound.
    private static func slice(_ buffer: AVAudioPCMBuffer, from start: AVAudioFramePosition) -> AVAudioPCMBuffer? {
        let count = AVAudioFrameCount(AVAudioFramePosition(buffer.frameLength) - start)
        guard count > 0, !buffer.format.isInterleaved,
              let source = buffer.floatChannelData,
              let out = AVAudioPCMBuffer(pcmFormat: buffer.format, frameCapacity: count),
              let target = out.floatChannelData
        else { return nil }
        for channel in 0..<Int(buffer.format.channelCount) {
            target[channel].initialize(from: source[channel].advanced(by: Int(start)), count: Int(count))
        }
        out.frameLength = count
        return out
    }

    /// Stop every voice for an engine restart; returns where each one was.
    func suspendVoices() -> [UInt64: AVAudioFramePosition] {
        let now = ProcessInfo.processInfo.systemUptime
        let sampleRate = buffer?.format.sampleRate ?? 0
        var positions: [UInt64: AVAudioFramePosition] = [:]
        for (voice, var entry) in voices {
            let played = (now - entry.startedAt) * sampleRate * Double(entry.speed.rate)
            positions[voice] = entry.startFrame + AVAudioFramePosition(max(played, 0))
            entry.generation += 1
            voices[voice] = entry
            entry.node.stop()
        }
        return positions
    }

    func resumeVoices(_ positions: [UInt64: AVAudioFramePosition]) {
        for (voice, position) in positions {
            guard let entry = voices[voice] else { continue }
            if schedule(voice, from: position) {
                entry.node.play()
            } else {
                end(voice)
            }
        }
    }

    func endAllVoices() {
        for voice in Array(voices.keys) {
            end(voice)
        }
    }

    private func finished(voice: UInt64, generation: Int) {
        guard let entry = voices[voice], entry.generation == generation else { return }
        // A stopped engine flushes its schedules; the restart reschedules them.
        guard SoundEngine.shared.engine.isRunning else { return }
        end(voice)
    }

    private func end(_ voice: UInt64) {
        guard let entry = voices.removeValue(forKey: voice) else { return }
        entry.node.stop()
        detach(entry)
        emit("sound.ended", ["voice": voice])
    }

    func stop(voice: UInt64) {
        guard let entry = voices.removeValue(forKey: voice) else { return }
        entry.node.stop()
        detach(entry)
    }

    func release() {
        released = true
        let all = voices.values
        voices.removeAll()
        for entry in all {
            entry.node.stop()
            detach(entry)
        }
        buffer = nil
    }

    private func detach(_ entry: Voice) {
        let engine = SoundEngine.shared.engine
        engine.detach(entry.node)
        engine.detach(entry.speed)
        engine.detach(entry.mixer)
        SoundEngine.shared.stopIfIdle()
    }
}

// MARK: - Session and routes

@MainActor
private final class Session {
    private var earpiece = false
    private var observing = false
    private var lastRoute = ""
    private var proximityObserver: NSObjectProtocol?
    private var near = false

    private func emit(_ event: [String: Any]) {
        AudioBackend.shared.emit(event)
    }

    /// `activated` runs on the main thread once the session answered an activation, refused or not.
    func apply(
        active: Bool, focus: String?, obeySilentSwitch: Bool, earpiece wantsEarpiece: Bool, proximity: Bool,
        activated done: @escaping @MainActor @Sendable () -> Void
    ) {
        #if os(iOS)
        guard active else {
            let left = earpiece
            earpiece = false
            LxAudioSession.owner.release(.audio, reset: left) {
                onMain { [weak self] in
                    if left { self?.emitRoute(reason: "override", lost: false, force: true) }
                }
            }
            setProximity(false)
            return
        }
        var setup: AudioSessionSetup
        if wantsEarpiece {
            // `.playAndRecord` routes to the receiver unless told otherwise.
            setup = AudioSessionSetup(category: .playAndRecord, options: [.allowBluetoothA2DP], clearsOverride: true)
            if focus == "duck" { setup.options.insert(.duckOthers) }
            if focus == "mix" { setup.options.insert(.mixWithOthers) }
        } else if obeySilentSwitch {
            setup = AudioSessionSetup(category: focus == "exclusive" ? .soloAmbient : .ambient)
        } else {
            setup = AudioSessionSetup(category: .playback)
            if focus == "duck" { setup.options = [.duckOthers] }
            if focus == "mix" { setup.options = [.mixWithOthers] }
        }
        LxAudioSession.owner.claim(.audio, setup) { result in
            onMain { [weak self] in
                if case .failure(let error) = result {
                    _ = LXLog.warn("audio session update failed", category: "Audio", error: error)
                }
                if let self {
                    if wantsEarpiece != self.earpiece {
                        self.earpiece = wantsEarpiece
                        self.emitRoute(reason: "override", lost: false, force: true)
                    }
                    self.setProximity(proximity)
                }
                done()
            }
        }
        #endif
    }

    #if os(iOS)
    private func setProximity(_ enabled: Bool) {
        let device = UIDevice.current
        if enabled == device.isProximityMonitoringEnabled { return }
        device.isProximityMonitoringEnabled = enabled
        if enabled, device.isProximityMonitoringEnabled {
            proximityObserver = NotificationCenter.default.addObserver(
                forName: UIDevice.proximityStateDidChangeNotification, object: device, queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated { self?.proximityChanged() }
            }
        } else if !enabled {
            if let observer = proximityObserver {
                NotificationCenter.default.removeObserver(observer)
            }
            proximityObserver = nil
            if near {
                near = false
                emit(["event": "proximity", "near": false])
            }
        }
    }

    private func proximityChanged() {
        let isNear = UIDevice.current.proximityState
        if isNear != near {
            near = isNear
            emit(["event": "proximity", "near": isNear])
        }
    }
    #endif

    func observeRoutes() {
        if observing {
            emitRoute(reason: "other", lost: false, force: true)
            return
        }
        observing = true
        #if os(iOS)
        let center = NotificationCenter.default
        let session = AVAudioSession.sharedInstance()
        center.addObserver(forName: AVAudioSession.routeChangeNotification, object: session, queue: .main) { [weak self] note in
            let raw = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
            MainActor.assumeIsolated { self?.routeChanged(raw.flatMap(AVAudioSession.RouteChangeReason.init)) }
        }
        center.addObserver(forName: AVAudioSession.interruptionNotification, object: session, queue: .main) { [weak self] note in
            let info = note.userInfo ?? [:]
            let type = (info[AVAudioSessionInterruptionTypeKey] as? UInt).flatMap(AVAudioSession.InterruptionType.init)
            let options = (info[AVAudioSessionInterruptionOptionKey] as? UInt).map(AVAudioSession.InterruptionOptions.init) ?? []
            let suspended = (info[AVAudioSessionInterruptionReasonKey] as? UInt) == AVAudioSession.InterruptionReason.appWasSuspended.rawValue
            MainActor.assumeIsolated {
                self?.interrupted(type: type, shouldResume: options.contains(.shouldResume), appWasSuspended: suspended)
            }
        }
        #else
        observeDefaultOutput()
        #endif
        emitRoute(reason: "other", lost: false, force: true)
    }

    #if os(iOS)
    private func routeChanged(_ reason: AVAudioSession.RouteChangeReason?) {
        switch reason {
        case .newDeviceAvailable: emitRoute(reason: "device_added", lost: false)
        case .oldDeviceUnavailable: emitRoute(reason: "device_removed", lost: true, force: true)
        case .override: emitRoute(reason: "override", lost: false)
        default: emitRoute(reason: "other", lost: false)
        }
    }

    private func interrupted(type: AVAudioSession.InterruptionType?, shouldResume: Bool, appWasSuspended: Bool) {
        switch type {
        case .began:
            // A suspension notice arrives late, after the app is back; the
            // hide already paused everything.
            if appWasSuspended { return }
            emit(["event": "interruption", "phase": "began", "reason": "otherApp", "shouldResume": false])
            // After the event: the recording it ends must not give players back before the system does.
            Microphone.shared.interrupt()
        case .ended:
            emit(["event": "interruption", "phase": "ended", "reason": "otherApp", "shouldResume": shouldResume])
        default:
            break
        }
    }
    #endif

    private func emitRoute(reason: String, lost: Bool, force: Bool = false) {
        let (output, name) = currentRoute()
        let key = "\(output)|\(name ?? "")"
        if !force && key == lastRoute { return }
        lastRoute = key
        var event: [String: Any] = ["event": "route", "output": output, "reason": reason, "lost": lost]
        if let name { event["name"] = name }
        emit(event)
    }

    private func currentRoute() -> (String, String?) {
        #if os(iOS)
        guard let port = AVAudioSession.sharedInstance().currentRoute.outputs.first else {
            return (earpiece ? "earpiece" : "speaker", nil)
        }
        let name = port.portName.isEmpty ? nil : port.portName
        switch port.portType {
        case .builtInSpeaker: return ("speaker", nil)
        case .builtInReceiver: return ("earpiece", nil)
        case .headphones, .headsetMic: return ("headphones", name)
        case .bluetoothA2DP, .bluetoothLE, .bluetoothHFP: return ("bluetooth", name)
        case .usbAudio: return ("usb", name)
        case .HDMI: return ("hdmi", name)
        case .airPlay: return ("airplay", name)
        default: return ("other", name)
        }
        #else
        return MacOutput.current()
        #endif
    }

    #if os(macOS)
    private var watchedDevice: AudioDeviceID = 0
    private var dataSourceListener: AudioObjectPropertyListenerBlock?

    private func observeDefaultOutput() {
        var address = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDefaultOutputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        AudioObjectAddPropertyListenerBlock(AudioObjectID(kAudioObjectSystemObject), &address, .main) { [weak self] _, _ in
            MainActor.assumeIsolated { self?.outputChanged() }
        }
        watchDataSource()
    }

    /// Headphones on the built-in device show up as a data source change.
    private func watchDataSource() {
        let device = MacOutput.defaultDevice()
        guard device != 0, device != watchedDevice else { return }
        var address = AudioObjectPropertyAddress(
            mSelector: kAudioDevicePropertyDataSource,
            mScope: kAudioDevicePropertyScopeOutput,
            mElement: kAudioObjectPropertyElementMain
        )
        if watchedDevice != 0, let previous = dataSourceListener {
            AudioObjectRemovePropertyListenerBlock(watchedDevice, &address, .main, previous)
            dataSourceListener = nil
        }
        watchedDevice = device
        let block: AudioObjectPropertyListenerBlock = { [weak self] _, _ in
            MainActor.assumeIsolated { self?.outputChanged() }
        }
        dataSourceListener = block
        AudioObjectAddPropertyListenerBlock(device, &address, .main, block)
    }

    private func outputChanged() {
        let previous = lastRoute.split(separator: "|").first.map(String.init) ?? "speaker"
        let (output, _) = MacOutput.current()
        let external: Set<String> = ["headphones", "bluetooth", "usb", "hdmi", "airplay"]
        let lost = external.contains(previous) && !external.contains(output)
        watchDataSource()
        emitRoute(reason: lost ? "device_removed" : (external.contains(output) ? "device_added" : "other"), lost: lost)
    }
    #endif
}

#if os(macOS)
private enum MacOutput {
    static func defaultDevice() -> AudioDeviceID {
        var device = AudioDeviceID(0)
        var size = UInt32(MemoryLayout<AudioDeviceID>.size)
        var address = AudioObjectPropertyAddress(
            mSelector: kAudioHardwarePropertyDefaultOutputDevice,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        let status = AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &device)
        return status == noErr ? device : 0
    }

    static func current() -> (String, String?) {
        let device = defaultDevice()
        guard device != 0 else { return ("speaker", nil) }
        var transport: UInt32 = 0
        var size = UInt32(MemoryLayout<UInt32>.size)
        var address = AudioObjectPropertyAddress(
            mSelector: kAudioDevicePropertyTransportType,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain
        )
        AudioObjectGetPropertyData(device, &address, 0, nil, &size, &transport)

        var cfName: Unmanaged<CFString>?
        size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
        address.mSelector = kAudioObjectPropertyName
        AudioObjectGetPropertyData(device, &address, 0, nil, &size, &cfName)
        let name = cfName?.takeRetainedValue() as String?

        switch transport {
        case kAudioDeviceTransportTypeBuiltIn:
            var source: UInt32 = 0
            size = UInt32(MemoryLayout<UInt32>.size)
            address.mSelector = kAudioDevicePropertyDataSource
            address.mScope = kAudioDevicePropertyScopeOutput
            AudioObjectGetPropertyData(device, &address, 0, nil, &size, &source)
            return source == 0x6864_706E /* 'hdpn' */ ? ("headphones", name) : ("speaker", nil)
        case kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE:
            return ("bluetooth", name)
        case kAudioDeviceTransportTypeUSB:
            return ("usb", name)
        case kAudioDeviceTransportTypeHDMI, kAudioDeviceTransportTypeDisplayPort:
            return ("hdmi", name)
        case kAudioDeviceTransportTypeAirPlay:
            return ("airplay", name)
        default:
            return ("other", name)
        }
    }
}
#endif

/// Posts a `RecordStatus` word per change.
@MainActor
private final class Microphone {
    static let shared = Microphone()
    private var active: UInt64?
    private var engine: AVAudioEngine?
    private var observer: NSObjectProtocol?

    func start(_ id: UInt64) {
        active = id
        let answered: @Sendable (Bool) -> Void = { granted in
            onMain { Microphone.shared.open(id, granted: granted) }
        }
        #if os(iOS)
        PermissionManager.ensureMicrophoneAccess(for: .microphone, completion: answered)
        #else
        // Before the prompt: there is nothing to permit.
        guard AVCaptureDevice.default(for: .audio) != nil else { return post(id, "missing") }
        AVCaptureDevice.requestAccess(for: .audio, completionHandler: answered)
        #endif
    }

    private func open(_ id: UInt64, granted: Bool) {
        guard active == id else { return }
        guard granted else { return post(id, "denied") }
        post(id, "opening")
        #if os(iOS)
        let setup = AudioSessionSetup(category: .playAndRecord, options: [.defaultToSpeaker, .allowBluetooth])
        LxAudioSession.owner.claim(.microphone, setup) { result in
            onMain {
                let mic = Microphone.shared
                guard mic.active == id else { return }
                // A call or another app holds the session.
                guard case .success = result else { return mic.post(id, "interrupted") }
                guard AVAudioSession.sharedInstance().isInputAvailable else { return mic.post(id, "missing") }
                mic.listen(id)
            }
        }
        #else
        listen(id)
        #endif
    }

    private func listen(_ id: UInt64) {
        let input = AVAudioEngine()
        let node = input.inputNode
        let format = node.outputFormat(forBus: 0)
        guard format.sampleRate > 0, format.channelCount > 0, !format.isInterleaved,
              format.commonFormat == .pcmFormatFloat32 else { return post(id, "failed") }
        node.installTap(onBus: 0, bufferSize: 2048, format: format, block: Self.tap(id))
        engine = input
        do {
            try input.start()
            observer = NotificationCenter.default.addObserver(
                forName: .AVAudioEngineConfigurationChange, object: input, queue: .main
            ) { _ in
                // Later: an engine released inside its own notification can deadlock.
                DispatchQueue.main.async {
                    let mic = Microphone.shared
                    guard mic.active == id else { return }
                    mic.detach()
                    mic.listen(id)
                }
            }
        } catch {
            post(id, "failed")
        }
    }

    private func post(_ id: UInt64, _ status: String) {
        _ = onCallback(id, true, status)
    }

    // Construct outside MainActor because AVAudioEngine invokes this on its tap thread.
    nonisolated private static func tap(_ id: UInt64) -> AVAudioNodeTapBlock {
        { buffer, _ in
            guard let planes = buffer.floatChannelData else { return }
            let count = Int(buffer.format.channelCount)
            var pcm = [Int16]()
            pcm.reserveCapacity(Int(buffer.frameLength) * count)
            for frame in 0..<Int(buffer.frameLength) {
                for channel in 0..<count {
                    let value = max(-1, min(1, planes[channel][frame]))
                    pcm.append(Int16(value * 32767).littleEndian)
                }
            }
            pcm.withUnsafeBytes { bytes in
                _ = onAudioPcm(id, UInt32(buffer.format.sampleRate), UInt32(count), bytes.bindMemory(to: UInt8.self))
            }
        }
    }

    func interrupt() {
        if let id = active { post(id, "interrupted") }
    }

    private func detach() {
        if let observer { NotificationCenter.default.removeObserver(observer) }
        observer = nil
        engine?.inputNode.removeTap(onBus: 0)
        engine?.stop()
        engine = nil
    }

    func stop(_ id: UInt64) {
        guard active == id else { return }
        active = nil
        detach()
        #if os(iOS)
        LxAudioSession.owner.release(.microphone)
        #endif
    }
}
