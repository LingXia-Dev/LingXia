use lingxia_error::Error;
use std::future::Future;

pub const DEFAULT_LOCATION_TIMEOUT_MS: u32 = 10_000;

#[derive(Debug, Clone, Default)]
pub struct LocationRequest {
    pub is_high_accuracy: bool,
    pub high_accuracy_expire_time: Option<u32>,
    pub include_altitude: bool,
}

impl LocationRequest {
    pub fn effective_timeout_ms(&self) -> u32 {
        self.high_accuracy_expire_time
            .unwrap_or(DEFAULT_LOCATION_TIMEOUT_MS)
    }
}

/// One fix. Fields a platform does not report are `None`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: Option<f64>,
    pub altitude: Option<f64>,
    pub speed: Option<f64>,
    pub vertical_accuracy: Option<f64>,
    pub horizontal_accuracy: Option<f64>,
}

impl Position {
    /// The JSON object every SDK answers with.
    #[cfg_attr(
        not(any(target_os = "android", target_env = "ohos", target_vendor = "apple")),
        allow(dead_code)
    )]
    pub(crate) fn from_native(payload: &str) -> Result<Self, Error> {
        let parsed: serde_json::Value = serde_json::from_str(payload)
            .map_err(|e| Error::internal(format!("device.location invalid payload: {e}")))?;
        let number = |key: &str| parsed.get(key).and_then(serde_json::Value::as_f64);
        Ok(Self {
            latitude: number("latitude").ok_or_else(|| {
                Error::internal("device.location payload missing numeric `latitude`")
            })?,
            longitude: number("longitude").ok_or_else(|| {
                Error::internal("device.location payload missing numeric `longitude`")
            })?,
            accuracy: number("accuracy"),
            altitude: number("altitude"),
            speed: number("speed"),
            vertical_accuracy: number("vertical_accuracy"),
            horizontal_accuracy: number("horizontal_accuracy"),
        })
    }
}

pub trait Location: Send + Sync + 'static {
    fn location_services_enabled(&self) -> Result<bool, Error>;

    fn current_location(
        &self,
        request: LocationRequest,
    ) -> impl Future<Output = Result<Position, Error>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_timeout_defaults_to_ten_seconds() {
        assert_eq!(LocationRequest::default().effective_timeout_ms(), 10_000);
    }

    #[test]
    fn a_native_fix_keeps_what_it_reports_and_needs_coordinates() {
        let full = Position::from_native(
            r#"{"latitude":37.33,"longitude":-122.03,"speed":1.5,"accuracy":5.0,"altitude":12.0,"vertical_accuracy":3.0,"horizontal_accuracy":5.0}"#,
        )
        .unwrap();
        assert_eq!((full.latitude, full.longitude), (37.33, -122.03));
        assert_eq!(full.altitude, Some(12.0));
        let minimal = Position::from_native(r#"{"latitude":1.0,"longitude":2.0}"#).unwrap();
        assert_eq!(minimal.speed, None);
        assert!(Position::from_native(r#"{"latitude":1.0}"#).is_err());
        assert!(Position::from_native("not json").is_err());
    }

    #[test]
    fn location_timeout_preserves_explicit_value() {
        let config = LocationRequest {
            high_accuracy_expire_time: Some(2_500),
            ..LocationRequest::default()
        };
        assert_eq!(config.effective_timeout_ms(), 2_500);
    }
}
