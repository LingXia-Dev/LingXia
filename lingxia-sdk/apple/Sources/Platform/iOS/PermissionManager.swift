#if os(iOS)
import AVFoundation
import CoreLocation
import Photos
import UIKit

enum PermissionManager {
    /// Each is kept until it is answered; the system answers all of them at once.
    @MainActor
    private static var locationRequesters: [LocationPermissionRequester] = []

    @MainActor
    static func ensureCameraAccess(
        for feature: PermissionFeature,
        completion: @escaping (Bool) -> Void
    ) {
        let status = AVCaptureDevice.authorizationStatus(for: .video)
        if status == .authorized {
            completion(true)
            return
        }
        PermissionGates.run(
            feature,
            permission: "camera",
            blocked: status != .notDetermined,
            declined: { completion(false) }
        ) { finish in
            guard status == .notDetermined else {
                finish(.deniedPermanently)
                completion(false)
                return
            }
            let reply = MainActorReply((finish, completion))
            AVCaptureDevice.requestAccess(for: .video) { granted in
                Task { @MainActor in
                    let (finish, completion) = reply.value
                    finish(granted ? .granted : .deniedPermanently)
                    completion(granted)
                }
            }
        }
    }

    @MainActor
    static func ensureMicrophoneAccess(
        for feature: PermissionFeature,
        completion: @escaping (Bool) -> Void
    ) {
        let audioSession = AVAudioSession.sharedInstance()
        let status = audioSession.recordPermission
        if status == .granted {
            completion(true)
            return
        }
        PermissionGates.run(
            feature,
            permission: "microphone",
            blocked: status != .undetermined,
            declined: { completion(false) }
        ) { finish in
            guard status == .undetermined else {
                finish(.deniedPermanently)
                completion(false)
                return
            }
            let reply = MainActorReply((finish, completion))
            // Answered off the main thread, and not imported as `@Sendable`: without the mark the
            // closure is main-actor bound and traps.
            audioSession.requestRecordPermission { @Sendable granted in
                Task { @MainActor in
                    let (finish, completion) = reply.value
                    finish(granted ? .granted : .deniedPermanently)
                    completion(granted)
                }
            }
        }
    }

    @MainActor
    static func ensurePhotoLibraryAccess(completion: @escaping (Bool) -> Void) {
        ensurePhotoAccess(.readWrite, feature: .mediaLibrary, completion: completion)
    }

    @MainActor
    static func ensurePhotoAccess(
        _ level: PHAccessLevel,
        feature: PermissionFeature,
        completion: @escaping (Bool) -> Void
    ) {
        let status = PHPhotoLibrary.authorizationStatus(for: level)
        if status == .authorized || status == .limited {
            completion(true)
            return
        }
        PermissionGates.run(
            feature,
            permission: "photos",
            blocked: status != .notDetermined,
            declined: { completion(false) }
        ) { finish in
            guard status == .notDetermined else {
                finish(.deniedPermanently)
                completion(false)
                return
            }
            let reply = MainActorReply((finish, completion))
            PHPhotoLibrary.requestAuthorization(for: level) { newStatus in
                Task { @MainActor in
                    let (finish, completion) = reply.value
                    let granted = newStatus == .authorized || newStatus == .limited
                    finish(granted ? .granted : .deniedPermanently)
                    completion(granted)
                }
            }
        }
    }

    /// Without it the system shows no location prompt, and never answers.
    static var declaresLocation: Bool {
        Bundle.main.object(forInfoDictionaryKey: "NSLocationWhenInUseUsageDescription") != nil
    }

    @MainActor
    static func ensureLocationWhenInUseAccess(
        for feature: PermissionFeature,
        completion: @escaping (Bool) -> Void
    ) {
        guard declaresLocation, CLLocationManager.locationServicesEnabled() else {
            completion(false)
            return
        }

        let status = CLLocationManager.authorizationStatus()
        if status == .authorizedAlways || status == .authorizedWhenInUse {
            completion(true)
            return
        }
        PermissionGates.run(
            feature,
            permission: "location",
            blocked: status != .notDetermined,
            declined: { completion(false) }
        ) { finish in
            guard status == .notDetermined else {
                finish(.deniedPermanently)
                completion(false)
                return
            }
            let requester = LocationPermissionRequester { requester, granted in
                Self.locationRequesters.removeAll { $0 === requester }
                finish(granted ? .granted : .deniedPermanently)
                completion(granted)
            }
            Self.locationRequesters.append(requester)
            requester.requestWhenInUseAuthorization()
        }
    }
}

@MainActor
private final class LocationPermissionRequester: NSObject {
    private let manager = CLLocationManager()
    private let completion: (LocationPermissionRequester, Bool) -> Void

    init(completion: @escaping (LocationPermissionRequester, Bool) -> Void) {
        self.completion = completion
        super.init()
        manager.delegate = self
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(becameActive),
            name: UIApplication.didBecomeActiveNotification,
            object: nil
        )
    }

    /// In the background the system drops the request without an answer.
    @objc private func becameActive() {
        if manager.authorizationStatus == .notDetermined {
            requestWhenInUseAuthorization()
        }
    }

    func requestWhenInUseAuthorization() {
        manager.requestWhenInUseAuthorization()
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        let status = manager.authorizationStatus
        switch status {
        case .authorizedAlways, .authorizedWhenInUse:
            completion(self, true)
        case .denied, .restricted:
            completion(self, false)
        case .notDetermined:
            break
        @unknown default:
            completion(self, false)
        }
    }
}

extension LocationPermissionRequester: @preconcurrency CLLocationManagerDelegate {}
#endif

/// Main-actor callbacks carried through a system completion that runs on another queue; they
/// are only called back on the main actor.
final class MainActorReply<T>: @unchecked Sendable {
    let value: T
    init(_ value: T) { self.value = value }
}
