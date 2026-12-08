//! Geolocation APIs for native Rust code.
//!
//! Use [`request`] to request one location fix from the host platform. The host
//! owns permission prompts and provider-specific behavior; this module returns a
//! typed result and maps platform failures into [`crate::Error`].
//!
//! # Example
//!
//! ```ignore
//! use lingxia::location::{self, LocationOptions};
//!
//! let fix = location::request(LocationOptions::high_accuracy()).await?;
//! log::info!("at {}, {}", fix.latitude, fix.longitude);
//! ```

use lingxia_platform::traits::location::{Location as PlatformLocation, LocationRequest, Position};
use serde::{Deserialize, Serialize};

/// Options for a single location request.
///
/// `high_accuracy` asks the platform for its more precise location mode and
/// requests altitude when available.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocationOptions {
    #[serde(default)]
    pub high_accuracy: bool,
}

impl LocationOptions {
    /// Creates a request using the platform default accuracy.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a request for the platform's more precise location mode.
    pub fn high_accuracy() -> Self {
        Self {
            high_accuracy: true,
        }
    }
}

/// A single resolved location fix.
///
/// Accuracy-related fields default to `0.0` when the host omits them.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default)]
    pub accuracy: f64,
    #[serde(default)]
    pub altitude: f64,
    #[serde(default)]
    pub speed: f64,
    #[serde(default)]
    pub vertical_accuracy: f64,
    #[serde(default)]
    pub horizontal_accuracy: f64,
}

impl From<Position> for Location {
    fn from(position: Position) -> Self {
        Self {
            latitude: position.latitude,
            longitude: position.longitude,
            accuracy: position.accuracy.unwrap_or_default(),
            altitude: position.altitude.unwrap_or_default(),
            speed: position.speed.unwrap_or_default(),
            vertical_accuracy: position.vertical_accuracy.unwrap_or_default(),
            horizontal_accuracy: position.horizontal_accuracy.unwrap_or_default(),
        }
    }
}

/// Requests one location fix from the host platform.
pub async fn request(options: LocationOptions) -> crate::Result<Location> {
    let config = LocationRequest {
        is_high_accuracy: options.high_accuracy,
        high_accuracy_expire_time: None,
        include_altitude: options.high_accuracy,
    };
    let position = crate::runtime::platform()?.current_location(config).await?;
    Ok(position.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_the_platform_omits_read_as_zero() {
        let fix: Location = Position {
            latitude: 1.0,
            longitude: 2.0,
            accuracy: Some(5.0),
            altitude: None,
            speed: None,
            vertical_accuracy: None,
            horizontal_accuracy: None,
        }
        .into();
        assert_eq!((fix.latitude, fix.longitude, fix.accuracy), (1.0, 2.0, 5.0));
        assert_eq!(fix.speed, 0.0);
    }
}
