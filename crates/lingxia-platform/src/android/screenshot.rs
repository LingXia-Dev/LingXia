use super::app::Platform;
use super::with_env;
use crate::traits::screenshot::{AppScreenshot, CapturedSurface, WindowInfo, composite_surfaces};
use async_trait::async_trait;
use base64::Engine as _;
use jni::objects::{JClass, JValue};
use jni::{jni_sig, jni_str};
use lingxia_error::Error;
use serde::Deserialize;

/// Envelope shape emitted by `AppScreenshot.kt`. The Java side always
/// reports `success=true` to `NativeApi.onCallback` and encodes the real
/// outcome in this JSON so failure messages survive the JNI hop intact
/// (the `success=false` branch of `on_callback` only carries a u32 code).
#[derive(Deserialize)]
struct ScreenshotEnvelope {
    ok: bool,
    #[serde(default)]
    data: Option<String>,
    #[serde(default)]
    error: Option<String>,
    /// GPU surfaces on screen, which the window capture leaves out.
    #[serde(default)]
    surfaces: Vec<CapturedSurface>,
}

#[async_trait]
impl AppScreenshot for Platform {
    async fn list_app_windows(&self) -> Result<Vec<WindowInfo>, Error> {
        // Android apps are activity-per-window; tracking richer info requires
        // ActivityLifecycleCallbacks instrumentation. For now report a single
        // "main" entry so the cross-platform API stays consistent — the
        // window selector is ignored on Android anyway.
        Ok(vec![WindowInfo {
            id: "main".to_string(),
            title: String::new(),
            focused: true,
            main: true,
            visible: true,
            width: 0,
            height: 0,
        }])
    }

    async fn take_app_screenshot(&self, window_id: Option<&str>) -> Result<Vec<u8>, Error> {
        // One window: an id that is not its own is refused, not ignored.
        if window_id.is_some() {
            self.resolve_app_window(window_id).await?;
        }
        let envelope_json = crate::rt::native_call(|callback_id| {
            let screenshot_class: &JClass =
                super::get_cached_class(super::CachedClass::AppScreenshot)
                    .map_err(|e| Error::internal(e.to_string()))?;
            with_env(|env| -> Result<(), Error> {
                env.call_static_method(
                    screenshot_class,
                    jni_str!("captureWindow"),
                    jni_sig!("(J)V"),
                    &[JValue::Long(callback_id as i64)],
                )?;
                Ok(())
            })
            .map_err(|e| Error::internal(format!("Failed to dispatch captureWindow: {}", e)))
        })
        .await?;

        let envelope: ScreenshotEnvelope = serde_json::from_str(&envelope_json).map_err(|e| {
            Error::internal(format!(
                "Failed to parse app screenshot envelope: {} (payload: {})",
                e, envelope_json
            ))
        })?;
        if !envelope.ok {
            return Err(Error::internal(
                envelope
                    .error
                    .unwrap_or_else(|| "unknown error".to_string()),
            ));
        }
        let data = envelope
            .data
            .ok_or_else(|| Error::internal("envelope ok=true but no data".to_string()))?;
        let capture = base64::engine::general_purpose::STANDARD
            .decode(data.trim())
            .map_err(|e| {
                Error::internal(format!("Failed to decode app screenshot base64: {}", e))
            })?;
        composite_surfaces(capture, &envelope.surfaces)
    }

    async fn resolve_app_window(&self, window_id: Option<&str>) -> Result<WindowInfo, Error> {
        crate::traits::screenshot::pick_app_window(self.list_app_windows().await?, window_id)
    }

    async fn bring_app_window_to_front(
        &self,
        _window_id: Option<&str>,
        _focus: bool,
    ) -> Result<WindowInfo, Error> {
        Err(Error::not_supported(
            "raising an app window on Android".to_string(),
        ))
    }

    async fn raise_app_window_if_hidden(&self) -> Result<Option<&'static str>, Error> {
        Err(Error::not_supported(
            "raising an app window on Android".to_string(),
        ))
    }
}
