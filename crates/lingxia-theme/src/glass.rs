//! What a theme says of glass: only whether it is drawn. How it looks is the renderer's.

use serde::{Deserialize, Serialize};

/// `Solid` draws glass as a plain fill on every device; `Auto` leaves it to the device.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GlassMode {
    Auto,
    Solid,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pack, default_pack};

    fn pack(glass: &str) -> Result<Pack, serde_json::Error> {
        serde_json::from_str(&format!(r#"{{"name":"a","version":1{glass}}}"#))
    }

    #[test]
    fn a_theme_says_only_whether_glass_is_drawn() {
        assert_eq!(
            pack(r#","glass":"solid""#).unwrap().glass,
            Some(GlassMode::Solid)
        );
        for refused in [r#","glass":"off""#, r#","glass":{"blurRadius":4}"#] {
            assert!(pack(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_theme_that_says_nothing_of_glass_is_written_without_it() {
        let written = serde_json::to_value(default_pack()).unwrap();
        assert!(written.get("glass").is_none());
    }
}
