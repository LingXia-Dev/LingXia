import Foundation
#if os(iOS)
import AVFoundation
#endif

/// The one caller of the process-wide audio session. Its calls wait on the system audio service,
/// for over a second at worst, so they run in order on `queue` and never on the main thread.
/// `Setup` is what a claim asks of the session.
final class AudioSessionOwner<Setup: Sendable>: @unchecked Sendable {
    enum Claimant: Hashable {
        case audio, capture, microphone
    }

    private struct Claim {
        let ticket: UInt64
        let setup: Setup
    }

    private let queue = DispatchQueue(label: "lingxia.audio.session", qos: .userInitiated)
    private let activate: @Sendable (Setup) throws -> Void
    private let deactivate: @Sendable (_ reset: Bool) -> Void
    private let lock = NSLock()
    // Under `lock`.
    private var claims: [Claimant: Claim] = [:]
    private var requests: UInt64 = 0
    /// The last activation that reached the session. On `queue` only.
    private var applied: UInt64 = 0

    init(
        activate: @escaping @Sendable (Setup) throws -> Void,
        deactivate: @escaping @Sendable (_ reset: Bool) -> Void
    ) {
        self.activate = activate
        self.deactivate = deactivate
    }

    private func locked<T>(_ body: () throws -> T) rethrows -> T {
        lock.lock()
        defer { lock.unlock() }
        return try body()
    }

    /// Activates the session for `claimant` until it releases; without one, only until the
    /// others' claims end. Playback that starts during a recording runs on the microphone's
    /// setup, and gets its own when the recording ends. `done` runs on `queue`, after the
    /// session answered.
    func claim(
        _ claimant: Claimant?, _ setup: Setup,
        done: @escaping @Sendable (Result<Void, Error>) -> Void
    ) {
        let (ticket, previous) = register(claimant, setup)
        queue.async { done(self.run(claimant, setup, ticket, previous)) }
    }

    /// `claim`, waiting for the session's answer: never on the main thread.
    func claimAndWait(_ claimant: Claimant, _ setup: Setup) throws {
        dispatchPrecondition(condition: .notOnQueue(.main))
        let (ticket, previous) = register(claimant, setup)
        try queue.sync { try run(claimant, setup, ticket, previous).get() }
    }

    private func register(_ claimant: Claimant?, _ setup: Setup) -> (UInt64, Claim?) {
        locked {
            requests += 1
            guard let claimant else { return (requests, nil) }
            let previous = claims.updateValue(Claim(ticket: requests, setup: setup), forKey: claimant)
            return (requests, previous)
        }
    }

    private func run(
        _ claimant: Claimant?, _ setup: Setup, _ ticket: UInt64, _ previous: Claim?
    ) -> Result<Void, Error> {
        // A playback category has no input and would end the recording. A microphone claimed
        // after this one is still queued and applies its own setup.
        let microphone = locked { claims[.microphone].flatMap { $0.ticket < ticket ? $0 : nil } }
        let held = claimant == nil || claimant == .audio ? microphone : nil
        let result = Result { try activate(held?.setup ?? setup) }
        switch result {
        case .success:
            applied = held?.ticket ?? ticket
        case .failure:
            // A refused claim leaves what the claimant held before it.
            locked {
                if let claimant, claims[claimant]?.ticket == ticket { claims[claimant] = previous }
            }
        }
        return result
    }

    /// Ends `claimant`'s claim. The session deactivates only when nothing claims it by then and
    /// nothing asked for it since; a claim left behind gets its own setup back.
    /// `reset` returns the category to ambient first.
    func release(
        _ claimant: Claimant, reset: Bool = false, done: (@Sendable () -> Void)? = nil
    ) {
        let asked: UInt64? = locked {
            claims.removeValue(forKey: claimant) == nil ? nil : requests
        }
        guard let asked else { return }
        queue.async {
            let (newer, left) = self.locked {
                (self.requests != asked, self.claims.values.max { $0.ticket < $1.ticket })
            }
            if !newer {
                if let left {
                    if left.ticket != self.applied, (try? self.activate(left.setup)) != nil {
                        self.applied = left.ticket
                    }
                } else {
                    self.deactivate(reset)
                }
            }
            done?()
        }
    }
}

#if os(iOS)
struct AudioSessionSetup: Sendable {
    let category: AVAudioSession.Category
    var mode: AVAudioSession.Mode = .default
    var options: AVAudioSession.CategoryOptions = []
    /// Drops an output override, so `.playAndRecord` uses the receiver.
    var clearsOverride = false
    var activation: AVAudioSession.SetActiveOptions = []
}

enum LxAudioSession {
    static let owner = AudioSessionOwner<AudioSessionSetup>(
        activate: { setup in
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(setup.category, mode: setup.mode, options: setup.options)
            if setup.clearsOverride { try session.overrideOutputAudioPort(.none) }
            try session.setActive(true, options: setup.activation)
        },
        deactivate: { reset in
            let session = AVAudioSession.sharedInstance()
            if reset { try? session.setCategory(.ambient, mode: .default, options: []) }
            try? session.setActive(false, options: .notifyOthersOnDeactivation)
        }
    )
}
#endif
