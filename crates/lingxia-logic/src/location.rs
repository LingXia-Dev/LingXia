use crate::i18n::{js_error, js_invalid_parameter_error};
use lingxia_platform::traits::location::{Location, LocationRequest, Position};
use lingxia_platform::traits::permissions::{PermissionKind, PermissionState, Permissions};
use lxapp::LxApp;
use rong::function::Optional;
use rong::{FromJSObject, IntoJSObject, JSContext, JSObject, JSResult};

/// Coordinate conversion: WGS84 to GCJ02 (Mars coordinate system)
/// Reference: https://github.com/wandergis/coordtransform
fn wgs84_to_gcj02(wgs_lat: f64, wgs_lng: f64) -> (f64, f64) {
    const A: f64 = 6378245.0;
    const EE: f64 = 0.006_693_421_622_965_943;

    if out_of_china(wgs_lat, wgs_lng) {
        return (wgs_lat, wgs_lng);
    }

    let mut d_lat = transform_lat(wgs_lng - 105.0, wgs_lat - 35.0);
    let mut d_lng = transform_lng(wgs_lng - 105.0, wgs_lat - 35.0);
    let rad_lat = wgs_lat / 180.0 * std::f64::consts::PI;
    let mut magic = (1.0 - EE * rad_lat.sin() * rad_lat.sin()).sqrt();
    magic = (A * (1.0 - EE)) / (magic * magic * magic);
    d_lat = (d_lat * 180.0) / ((A * (1.0 - EE)) / (magic * magic * magic) * std::f64::consts::PI);
    d_lng = (d_lng * 180.0) / (A / magic * rad_lat.cos() * std::f64::consts::PI);

    (wgs_lat + d_lat, wgs_lng + d_lng)
}

fn out_of_china(lat: f64, lng: f64) -> bool {
    !(72.004..=137.8347).contains(&lng) || !(0.8293..=55.8271).contains(&lat)
}

fn transform_lat(lng: f64, lat: f64) -> f64 {
    let mut ret =
        -100.0 + 2.0 * lng + 3.0 * lat + 0.2 * lat * lat + 0.1 * lng * lat + 0.2 * lng.abs().sqrt();
    ret += (20.0 * (6.0 * lng * std::f64::consts::PI).sin()
        + 20.0 * (2.0 * lng * std::f64::consts::PI).sin())
        * 2.0
        / 3.0;
    ret += (20.0 * (lat * std::f64::consts::PI).sin()
        + 40.0 * ((lat / 3.0) * std::f64::consts::PI).sin())
        * 2.0
        / 3.0;
    ret += (160.0 * ((lat / 12.0) * std::f64::consts::PI).sin()
        + 320.0 * ((lat * std::f64::consts::PI) / 30.0).sin())
        * 2.0
        / 3.0;
    ret
}

fn transform_lng(lng: f64, lat: f64) -> f64 {
    let mut ret =
        300.0 + lng + 2.0 * lat + 0.1 * lng * lng + 0.1 * lng * lat + 0.1 * lng.abs().sqrt();
    ret += (20.0 * (6.0 * lng * std::f64::consts::PI).sin()
        + 20.0 * (2.0 * lng * std::f64::consts::PI).sin())
        * 2.0
        / 3.0;
    ret += (20.0 * (lng * std::f64::consts::PI).sin()
        + 40.0 * ((lng / 3.0) * std::f64::consts::PI).sin())
        * 2.0
        / 3.0;
    ret += (150.0 * ((lng / 12.0) * std::f64::consts::PI).sin()
        + 300.0 * ((lng / 30.0) * std::f64::consts::PI).sin())
        * 2.0
        / 3.0;
    ret
}

/// Location options from JavaScript
#[derive(FromJSObject)]
#[ts_skip]
struct JSLocationOptions {
    #[js_name = "coordinates"]
    coordinate_type: Option<String>,
    accuracy: Option<String>,
    signal: Option<JSObject>,
}

/// Where the device is, from one location fix.
#[derive(Debug, Clone, IntoJSObject)]
pub struct LocationInfo {
    /// Latitude in degrees, -90 to 90; negative is south.
    latitude: f64,
    /// Longitude in degrees, -180 to 180; negative is west.
    longitude: f64,
    /// Speed in meters per second, when the fix has one.
    speed: Option<f64>,
    /// How far off the position may be, in meters; smaller is more precise.
    accuracy: Option<f64>,
    /// Altitude in meters, when the fix has one.
    altitude: Option<f64>,
    /// How far off the altitude may be, in meters.
    #[js_name = "verticalAccuracy"]
    vertical_accuracy: Option<f64>,
}

impl From<Position> for LocationInfo {
    fn from(position: Position) -> Self {
        Self {
            latitude: position.latitude,
            longitude: position.longitude,
            speed: position.speed,
            // A host that reports only the horizontal figure reports it as the accuracy.
            accuracy: position.accuracy.or(position.horizontal_accuracy),
            altitude: position.altitude,
            vertical_accuracy: position.vertical_accuracy,
        }
    }
}

/// The device's position, in WGS-84 unless `coordinates` says otherwise.
/// Rejects when permission is denied or location is off; abort `signal` to stop waiting.
///
/// @permission location, asked the first time.
///
/// @example
/// ```ts
/// const { latitude, longitude } = await lx.device.location();
/// showOnMap(latitude, longitude);
/// ```
///
/// @throws {E_ABORT} `signal` was aborted.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
/// @throws {E_INVALID_ARG} An unknown `coordinates` value.
/// @throws {E_PERMISSION_DENIED} The person refused location access.
/// @throws {E_INVALID_STATE} Location services are off.
async fn get_location(
    ctx: JSContext,
    options: Optional<JSLocationOptions>,
) -> JSResult<LocationInfo> {
    let mut options = options;
    let signal = options.0.as_mut().and_then(|opts| opts.signal.take());
    let lxapp = LxApp::from_ctx(&ctx)?;
    let requested_type = options
        .as_ref()
        .and_then(|opts| opts.coordinate_type.as_deref())
        .unwrap_or("wgs84");
    if requested_type != "wgs84" && requested_type != "gcj02" {
        return Err(js_invalid_parameter_error(format!(
            "device.location invalid coordinates: {}",
            requested_type
        )));
    }

    let accuracy = options
        .as_ref()
        .and_then(|opts| opts.accuracy.as_deref())
        .unwrap_or("balanced");
    if accuracy != "balanced" && accuracy != "high" {
        return Err(js_invalid_parameter_error(format!(
            "device.location accuracy must be 'balanced' or 'high': {accuracy}"
        )));
    }
    let config = LocationRequest {
        is_high_accuracy: accuracy == "high",
        high_accuracy_expire_time: None,
        include_altitude: true,
    };

    let request = async {
        if !lxapp.may_show()
            && !matches!(
                lxapp.platform.permission(PermissionKind::Location).await,
                Ok(PermissionState::Granted)
            )
        {
            crate::ui::ensure_may_show(&lxapp, "device.location")?.await?;
        }
        lxapp
            .platform
            .current_location(config)
            .await
            .map_err(js_error)
    };
    match crate::task_object::abortable(&ctx, signal, request).await {
        Ok(data) => {
            let mut location = LocationInfo::from(data);

            // If GCJ02 coordinate system is requested, perform coordinate conversion
            if requested_type == "gcj02" {
                let (gcj_lat, gcj_lng) = wgs84_to_gcj02(location.latitude, location.longitude);
                location.latitude = gcj_lat;
                location.longitude = gcj_lng;
            }

            Ok(location)
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace DeviceApi = crate::namespace::device(ctx)?;
        fn location(
            ts_params = "options?: LocationOptions",
            ts_return = "Promise<LocationInfo>"
        ) = get_location;
    }
}
