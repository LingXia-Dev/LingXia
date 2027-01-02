#if os(macOS)
import CoreLocation

@MainActor
enum PermissionManager {
    /// Each is kept until it is answered; the system answers all of them at once.
    private static var locationRequesters: [LocationPermissionRequester] = []

    static func ensureLocationWhenInUseAccess(completion: @escaping (Bool) -> Void) {
        guard CLLocationManager.locationServicesEnabled() else {
            completion(false)
            return
        }

        let status = CLLocationManager().authorizationStatus
        switch status {
        case .authorizedAlways, .authorizedWhenInUse:
            completion(true)
        case .denied, .restricted:
            completion(false)
        case .notDetermined:
            let requester = LocationPermissionRequester { requester, granted in
                Self.locationRequesters.removeAll { $0 === requester }
                completion(granted)
            }
            Self.locationRequesters.append(requester)
            requester.requestWhenInUseAuthorization()
        @unknown default:
            completion(false)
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
    }

    func requestWhenInUseAuthorization() {
        manager.requestWhenInUseAuthorization()
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        switch manager.authorizationStatus {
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
