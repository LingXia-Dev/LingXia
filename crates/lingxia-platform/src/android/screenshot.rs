use super::app::Platform;
use super::with_env;
use crate::traits::screenshot::{
    CapturedSurface, EncodedScreenshot, NativeScreenshot, ScreenshotQuality, WindowInfo,
    composite_rgba_surfaces_with_quality, composite_surfaces, png_dimensions,
    transcode_png_screenshot,
};
use async_trait::async_trait;
use jni::objects::{JClass, JValue};
use jni::{jni_sig, jni_str};
use lingxia_error::Error;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::oneshot;

const FORMAT_PNG: i32 = 0;
const FORMAT_RGBA_PREMUL: i32 = 1;
const FORMAT_JPEG: i32 = 2;
const SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(15);

fn quality_code(quality: ScreenshotQuality) -> i32 {
    match quality {
        ScreenshotQuality::Low => 0,
        ScreenshotQuality::Medium => 1,
        ScreenshotQuality::High => 2,
    }
}

struct ScreenshotCallbackPayload {
    ok: bool,
    format: i32,
    width: u32,
    height: u32,
    bytes: Vec<u8>,
    surfaces_json: String,
    error: String,
}

static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

fn pending_requests() -> &'static Mutex<HashMap<u64, oneshot::Sender<ScreenshotCallbackPayload>>> {
    static PENDING: OnceLock<Mutex<HashMap<u64, oneshot::Sender<ScreenshotCallbackPayload>>>> =
        OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Called from `Java_com_lingxia_app_NativeApi_onAppScreenshotResult` on Android's
/// background screenshot thread to complete a pending `take_app_screenshot` request.
pub fn deliver_app_screenshot_result(
    request_id: u64,
    ok: bool,
    format: i32,
    width: i32,
    height: i32,
    bytes: Vec<u8>,
    surfaces_json: String,
    error: String,
) -> bool {
    let sender = pending_requests()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&request_id));
    let Some(sender) = sender else {
        return false;
    };
    let _ = sender.send(ScreenshotCallbackPayload {
        ok,
        format,
        width: width.max(0) as u32,
        height: height.max(0) as u32,
        bytes,
        surfaces_json,
        error,
    });
    true
}

async fn capture_android_payload(
    platform: &Platform,
    window_id: Option<&str>,
    quality: ScreenshotQuality,
) -> Result<ScreenshotCallbackPayload, Error> {
    // One window: an id that is not its own is refused, not ignored.
    if window_id.is_some() {
        platform.resolve_app_window(window_id).await?;
    }

    let request_id = NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    pending_requests()
        .lock()
        .map_err(|_| Error::internal("Android screenshot pending map poisoned".to_string()))?
        .insert(request_id, tx);
    // A caller that stops waiting, by timeout or by dropping this future, takes its entry
    // with it: a capture that never calls back strands nothing.
    struct Pending(u64);
    impl Drop for Pending {
        fn drop(&mut self) {
            if let Ok(mut map) = pending_requests().lock() {
                map.remove(&self.0);
            }
        }
    }
    let _pending = Pending(request_id);

    let dispatch_result = (|| -> Result<(), Error> {
        let screenshot_class: &JClass = super::get_cached_class(super::CachedClass::AppScreenshot)
            .map_err(|e| Error::internal(e.to_string()))?;
        with_env(|env| -> Result<(), Error> {
            env.call_static_method(
                screenshot_class,
                jni_str!("captureWindow"),
                jni_sig!("(JI)V"),
                &[
                    JValue::Long(request_id as i64),
                    JValue::Int(quality_code(quality)),
                ],
            )?;
            Ok(())
        })
        .map_err(|e| Error::internal(format!("Failed to dispatch captureWindow: {}", e)))
    })();

    dispatch_result?;

    let payload = match tokio::time::timeout(SCREENSHOT_TIMEOUT, rx).await {
        Ok(Ok(payload)) => payload,
        Ok(Err(_)) => {
            return Err(Error::internal(
                "app screenshot request was canceled".to_string(),
            ));
        }
        Err(_) => return Err(Error::internal("app screenshot timed out".to_string())),
    };

    if !payload.ok {
        let msg = if payload.error.is_empty() {
            "unknown error".to_string()
        } else {
            payload.error
        };
        return Err(Error::internal(msg));
    }

    Ok(payload)
}

#[async_trait]
impl NativeScreenshot for Platform {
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
        Ok(self
            .take_app_screenshot_with_quality(window_id, ScreenshotQuality::High)
            .await?
            .bytes)
    }

    async fn take_app_screenshot_with_quality(
        &self,
        window_id: Option<&str>,
        quality: ScreenshotQuality,
    ) -> Result<EncodedScreenshot, Error> {
        let payload = capture_android_payload(self, window_id, quality).await?;

        if payload.format == FORMAT_JPEG
            && payload.surfaces_json.is_empty()
            && payload.width > 0
            && payload.height > 0
        {
            return Ok(EncodedScreenshot {
                bytes: payload.bytes,
                quality,
                width: payload.width,
                height: payload.height,
            });
        }

        if payload.format == FORMAT_PNG
            && payload.surfaces_json.is_empty()
            && quality == ScreenshotQuality::High
        {
            let (width, height) = png_dimensions(&payload.bytes).ok_or_else(|| {
                Error::internal("app screenshot returned invalid PNG dimensions".to_string())
            })?;
            return Ok(EncodedScreenshot {
                bytes: payload.bytes,
                quality,
                width,
                height,
            });
        }

        tokio::task::spawn_blocking(move || -> Result<EncodedScreenshot, Error> {
            let surfaces: Vec<CapturedSurface> = if payload.surfaces_json.is_empty() {
                Vec::new()
            } else {
                serde_json::from_str(&payload.surfaces_json).map_err(|e| {
                    Error::internal(format!("Failed to parse app screenshot surfaces: {}", e))
                })?
            };
            match payload.format {
                FORMAT_RGBA_PREMUL => {
                    let window =
                        image::RgbaImage::from_raw(payload.width, payload.height, payload.bytes)
                            .ok_or_else(|| {
                                Error::internal(format!(
                                    "app screenshot raw buffer size mismatch for {}x{}",
                                    payload.width, payload.height
                                ))
                            })?;
                    composite_rgba_surfaces_with_quality(window, &surfaces, true, quality)
                }
                FORMAT_PNG => {
                    let png = if surfaces.is_empty() {
                        payload.bytes
                    } else {
                        composite_surfaces(payload.bytes, &surfaces)?
                    };
                    transcode_png_screenshot(png, quality)
                }
                other => Err(Error::internal(format!(
                    "unsupported app screenshot format: {other}"
                ))),
            }
        })
        .await
        .map_err(|e| Error::internal(format!("app screenshot worker failed: {e}")))?
    }

    async fn resolve_app_window(&self, window_id: Option<&str>) -> Result<WindowInfo, Error> {
        crate::traits::screenshot::pick_app_window(self.list_app_windows().await?, window_id)
    }
}
