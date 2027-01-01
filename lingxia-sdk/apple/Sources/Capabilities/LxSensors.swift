import Foundation
import CLingXiaSwiftAPI
import CLingXiaRustAPI
#if os(iOS)
import CoreMotion
import UIKit
#endif

// Availability is queried once before starting the worker. Only that worker reads or
// reconfigures the manager afterwards. Polling lets Core Motion coalesce old readings.
enum LxSensors {
    #if os(iOS)
    nonisolated(unsafe) private static let manager = CMMotionManager()
    // The worker reads the calibrated field and then its matching attitude.
    nonisolated(unsafe) private static var compassSample: CMDeviceMotion?
    nonisolated(unsafe) private static var fieldPeriod: TimeInterval = 0
    nonisolated(unsafe) private static var attitudePeriod: TimeInterval = 0
    nonisolated(unsafe) private static var ratePeriod: TimeInterval = 0
    // The worker reads an attitude and then the force of the same update.
    nonisolated(unsafe) private static var attitudeSample: CMDeviceMotion?
    // A sample from before a restart belongs to the previous reference frame.
    nonisolated(unsafe) private static var motionStart: TimeInterval = 0

    // Core Motion may return before isActive changes. Only the sensor worker
    // waits, and only when starting a service, never while polling samples.
    nonisolated private static func awaitActivation(_ active: () -> Bool) -> Bool {
        let deadline = ProcessInfo.processInfo.systemUptime + 0.1
        while !active() {
            guard ProcessInfo.processInfo.systemUptime < deadline else { return false }
            Thread.sleep(forTimeInterval: 0.001)
        }
        return true
    }

    nonisolated private static var compassFrame: CMAttitudeReferenceFrame {
        CMMotionManager.availableAttitudeReferenceFrames().contains(.xMagneticNorthZVertical)
            ? .xMagneticNorthZVertical : .xArbitraryCorrectedZVertical
    }

    nonisolated private static var currentMotion: CMDeviceMotion? {
        manager.deviceMotion.flatMap { $0.timestamp >= motionStart ? $0 : nil }
    }

    // Compass, attitude and rotation rate share one Core Motion service. Request
    // magnetic correction only while a compass client holds a lease.
    nonisolated private static func updateMotion() -> Bool {
        guard let period = [fieldPeriod, attitudePeriod, ratePeriod].filter({ $0 > 0 }).min() else {
            manager.stopDeviceMotionUpdates()
            return true
        }
        let frame: CMAttitudeReferenceFrame = fieldPeriod > 0 ? compassFrame : .xArbitraryZVertical
        let restart = manager.isDeviceMotionActive && manager.attitudeReferenceFrame != frame
        if restart { manager.stopDeviceMotionUpdates() }
        manager.deviceMotionUpdateInterval = period
        if restart || !manager.isDeviceMotionActive {
            compassSample = nil
            attitudeSample = nil
            motionStart = ProcessInfo.processInfo.systemUptime
            manager.startDeviceMotionUpdates(using: frame)
        }
        if awaitActivation({ manager.isDeviceMotionActive && manager.attitudeReferenceFrame == frame }) { return true }
        manager.stopDeviceMotionUpdates()
        return false
    }
    #endif

    #if os(iOS)
    private static let lock = NSLock()
    nonisolated(unsafe) private static var rotation: UInt8 = 255
    nonisolated(unsafe) private static var asked: TimeInterval = 0
    @MainActor private static weak var scene: UIWindowScene?

    /// The scene whose display the page is on.
    @MainActor static func update(_ current: UIWindowScene) {
        scene = current
        refresh()
    }

    @MainActor private static func refresh() {
        let value: UInt8
        switch scene?.effectiveGeometry.interfaceOrientation {
        case .portrait: value = 0
        case .landscapeLeft: value = 1
        case .portraitUpsideDown: value = 2
        case .landscapeRight: value = 3
        default: return
        }
        lock.withLock { rotation = value }
    }
    #endif

    /// Clockwise quarter turns the display makes up for; 255 while it is unknown.
    nonisolated static func turns() -> UInt8 {
        #if os(iOS)
        // Flipping from one landscape to the other lays nothing out, so look while sampling.
        let now = ProcessInfo.processInfo.systemUptime
        let (value, due) = lock.withLock {
            let due = now - asked >= 0.2
            if due { asked = now }
            return (rotation, due)
        }
        if due { Task { @MainActor in refresh() } }
        return value
        #else
        return 255
        #endif
    }

    nonisolated static func available(input: UInt8) -> Bool {
        #if os(iOS)
        switch input {
        case 0: return manager.isAccelerometerAvailable
        case 1: return manager.isGyroAvailable && manager.isDeviceMotionAvailable
        case 2:
            return manager.isMagnetometerAvailable && manager.isDeviceMotionAvailable
                && CMMotionManager.availableAttitudeReferenceFrames().contains(compassFrame)
        case 3: return manager.isDeviceMotionAvailable
        default: return false
        }
        #else
        return false
        #endif
    }

    nonisolated static func set(input: UInt8, interval: UInt16) -> Bool {
        #if os(iOS)
        let period = Double(interval) / 1000
        switch input {
        case 0:
            if interval == 0 {
                manager.stopAccelerometerUpdates()
                return true
            }
            manager.accelerometerUpdateInterval = period
            if manager.isAccelerometerActive { return true }
            manager.startAccelerometerUpdates()
            if awaitActivation({ manager.isAccelerometerActive }) { return true }
            manager.stopAccelerometerUpdates()
            return false
        case 1, 2, 3:
            setMotionPeriod(input, period)
            if updateMotion() { return true }
            setMotionPeriod(input, 0)
            _ = updateMotion()
            return false
        default: return false
        }
        #else
        return false
        #endif
    }

    #if os(iOS)
    nonisolated private static func setMotionPeriod(_ input: UInt8, _ period: TimeInterval) {
        switch input {
        case 1: ratePeriod = period
        case 2:
            compassSample = nil
            fieldPeriod = period
        default:
            attitudeSample = nil
            attitudePeriod = period
        }
    }
    #endif

    nonisolated static func read(input: UInt8) -> SwiftSensorReading {
        let uptime = ProcessInfo.processInfo.systemUptime
        #if os(iOS)
        switch input {
        case 0:
            let g = -9.80665
            // Subtracting gravity needs force and attitude from one instant. Read the raw
            // accelerometer only when a consumer wants it faster than device motion runs.
            if let sample = attitudeSample,
               manager.deviceMotionUpdateInterval <= manager.accelerometerUpdateInterval {
                let (a, b) = (sample.gravity, sample.userAcceleration)
                return SwiftSensorReading(timestamp: sample.timestamp, uptime: uptime, x: g*(a.x+b.x), y: g*(a.y+b.y), z: g*(a.z+b.z), w: 0)
            }
            if let sample = manager.accelerometerData {
                let a = sample.acceleration
                return SwiftSensorReading(timestamp: sample.timestamp, uptime: uptime, x: g*a.x, y: g*a.y, z: g*a.z, w: 0)
            }
        case 1:
            // CMGyroData keeps the sensor's bias. Device motion removes it.
            if let sample = currentMotion {
                let r = sample.rotationRate
                return SwiftSensorReading(timestamp: sample.timestamp, uptime: uptime, x: r.x, y: r.y, z: r.z, w: 0)
            }
        case 2:
            if let sample = currentMotion {
                compassSample = manager.attitudeReferenceFrame == .xMagneticNorthZVertical && sample.heading >= 0
                    ? sample : nil
                let field = sample.magneticField
                let b = field.field
                // A vector uses three slots. The fourth carries CMMagneticFieldCalibrationAccuracy.
                return SwiftSensorReading(timestamp: sample.timestamp, uptime: uptime, x: b.x, y: b.y, z: b.z, w: Double(field.accuracy.rawValue))
            }
        case 3, 4:
            if input == 3 { attitudeSample = currentMotion }
            if let sample = (input == 4 ? compassSample : attitudeSample) {
                let q = sample.attitude.quaternion
                return SwiftSensorReading(timestamp: sample.timestamp, uptime: uptime, x: q.x, y: q.y, z: q.z, w: q.w)
            }
        default: break
        }
        #endif
        return SwiftSensorReading(timestamp: 0, uptime: uptime, x: 0, y: 0, z: 0, w: 0)
    }
}
