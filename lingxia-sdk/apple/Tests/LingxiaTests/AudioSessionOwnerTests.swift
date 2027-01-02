import XCTest
@testable import lingxia

final class AudioSessionOwnerTests: XCTestCase {
    private struct Refused: Error {}

    /// Records the session's calls; `gate` holds the next deactivation, as the system can.
    private final class System: @unchecked Sendable {
        private let lock = NSLock()
        private var log: [String] = []
        let entered = DispatchSemaphore(value: 0)
        let gate = DispatchSemaphore(value: 0)
        nonisolated(unsafe) var holds = false

        var calls: [String] { lock.withLock { log } }
        func note(_ call: String) { lock.withLock { log.append(call) } }

        func owner() -> AudioSessionOwner<String> {
            AudioSessionOwner(
                activate: { setup in
                    self.note("on \(setup)")
                    if setup == "bad" { throw Refused() }
                },
                deactivate: { reset in
                    if self.holds {
                        self.entered.signal()
                        self.gate.wait()
                    }
                    self.note(reset ? "off reset" : "off")
                }
            )
        }
    }

    private func claim(_ owner: AudioSessionOwner<String>, _ claimant: AudioSessionOwner<String>.Claimant?, _ setup: String)
        -> XCTestExpectation
    {
        let answered = expectation(description: setup)
        owner.claim(claimant, setup) { _ in answered.fulfill() }
        return answered
    }

    private func released(_ owner: AudioSessionOwner<String>, _ claimant: AudioSessionOwner<String>.Claimant) -> XCTestExpectation {
        let done = expectation(description: "released")
        owner.release(claimant) { done.fulfill() }
        return done
    }

    func testAClaimMadeDuringADeactivationDoesNotWaitAndLandsAfterIt() {
        let system = System()
        let owner = system.owner()
        wait(for: [claim(owner, .audio, "a")], timeout: 5)
        system.holds = true
        let off = released(owner, .audio)
        system.entered.wait()
        let asked = Date()
        let on = claim(owner, .audio, "b")
        XCTAssertLessThan(Date().timeIntervalSince(asked), 0.5)
        XCTAssertEqual(system.calls, ["on a"])
        system.gate.signal()
        wait(for: [off, on], timeout: 5)
        XCTAssertEqual(system.calls, ["on a", "off", "on b"])
    }

    func testAClaimMadeBeforeAQueuedDeactivationRunsSkipsIt() {
        let system = System()
        let owner = system.owner()
        wait(for: [claim(owner, .audio, "a")], timeout: 5)
        system.holds = true
        let first = released(owner, .audio)
        system.entered.wait()
        let again = claim(owner, .audio, "b")
        let second = released(owner, .audio)
        let last = claim(owner, .audio, "c")
        system.holds = false
        system.gate.signal()
        wait(for: [first, again, second, last], timeout: 5)
        XCTAssertEqual(system.calls, ["on a", "off", "on b", "on c"])
    }

    func testTheSessionStaysForAClaimLeftBehindAndGetsItsSetupBack() throws {
        let system = System()
        let owner = system.owner()
        wait(for: [claim(owner, .audio, "music")], timeout: 5)
        let recording = expectation(description: "recording")
        DispatchQueue.global().async {
            try? owner.claimAndWait(.capture, "record")
            recording.fulfill()
        }
        wait(for: [recording], timeout: 5)
        wait(for: [released(owner, .capture)], timeout: 5)
        XCTAssertEqual(system.calls, ["on music", "on record", "on music"])
        wait(for: [released(owner, .audio)], timeout: 5)
        XCTAssertEqual(system.calls.last, "off")
    }

    func testPlaybackKeepsTheMicrophonesSetupUntilTheRecordingEnds() {
        let system = System()
        let owner = system.owner()
        wait(for: [claim(owner, .microphone, "record")], timeout: 5)
        wait(for: [claim(owner, .audio, "music")], timeout: 5)
        wait(for: [claim(owner, nil, "video")], timeout: 5)
        XCTAssertEqual(Set(system.calls), ["on record"])
        wait(for: [released(owner, .microphone)], timeout: 5)
        XCTAssertEqual(system.calls.last, "on music")
        wait(for: [released(owner, .audio)], timeout: 5)
        XCTAssertEqual(system.calls.last, "off")
    }

    func testPlaybackEndingDuringARecordingLeavesTheSessionAlone() {
        let system = System()
        let owner = system.owner()
        wait(for: [claim(owner, .microphone, "record")], timeout: 5)
        wait(for: [claim(owner, .audio, "music")], timeout: 5)
        let before = system.calls
        wait(for: [released(owner, .audio)], timeout: 5)
        XCTAssertEqual(system.calls, before)
        wait(for: [released(owner, .microphone)], timeout: 5)
        XCTAssertEqual(system.calls.last, "off")
    }

    func testARefusedClaimReportsItsErrorAndHoldsNothing() {
        let system = System()
        let owner = system.owner()
        let refused = expectation(description: "refused")
        DispatchQueue.global().async {
            do {
                try owner.claimAndWait(.capture, "bad")
            } catch is Refused {
                refused.fulfill()
            } catch {}
        }
        wait(for: [refused], timeout: 5)
        owner.release(.capture)
        wait(for: [claim(owner, nil, "video")], timeout: 5)
        XCTAssertEqual(system.calls, ["on bad", "on video"])
    }
}
