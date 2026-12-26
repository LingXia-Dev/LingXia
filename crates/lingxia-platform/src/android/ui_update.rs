use super::app::Platform;
use crate::error::{chrome_callback_error, is_presenter_unavailable, presenter_unavailable};
use crate::traits::ui::{Appearance, LaunchHandoff, NativeChrome, NativeLaunchFace};
use jni::objects::{JClass, JValue};
use jni::sys::jlong;
use jni::{jni_sig, jni_str};
use lingxia_error::Error;

impl Appearance for Platform {
    fn host_appearance_dark(&self) -> bool {
        let Ok(lxapp_class) = super::get_cached_class(super::CachedClass::LxApp) else {
            return false;
        };
        super::with_env(|env| {
            env.call_static_method(
                lxapp_class,
                jni_str!("hostAppearanceDark"),
                jni_sig!("()Z"),
                &[],
            )
            .and_then(|value| value.z())
        })
        .unwrap_or(false)
    }

    fn set_host_color_mode(&self, dark: Option<bool>) {
        let Ok(lxapp_class) = super::get_cached_class(super::CachedClass::LxApp) else {
            return;
        };
        // -1 follows the system; 0 and 1 pin the app's own appearance.
        let mode = match dark {
            None => -1,
            Some(false) => 0,
            Some(true) => 1,
        };
        let _ = super::with_env(|env| {
            env.call_static_method(
                lxapp_class,
                jni_str!("setHostColorMode"),
                jni_sig!("(I)V"),
                &[JValue::Int(mode)],
            )
            .map(|_| ())
        });
    }

    fn host_roles_changed(&self) {
        let Ok(lxapp_class) = super::get_cached_class(super::CachedClass::LxApp) else {
            return;
        };
        let _ = super::with_env(|env| {
            env.call_static_method(
                lxapp_class,
                jni_str!("hostRolesChanged"),
                jni_sig!("()V"),
                &[],
            )
            .map(|_| ())
        });
    }

    fn apply_lxapp_appearance(&self, appid: &str, dark: bool) -> Result<(), Error> {
        let lxapp_class: &JClass = super::get_cached_class(super::CachedClass::LxApp)
            .map_err(|error| Error::internal(error.to_string()))?;
        super::with_env(|env| -> Result<(), Error> {
            let appid = env.new_string(appid)?;
            let applied = env.call_static_method(
                lxapp_class,
                jni_str!("applyAppearance"),
                jni_sig!("(Ljava/lang/String;Z)Z"),
                &[JValue::Object(&appid), JValue::Bool(dark)],
            )?;
            if applied.z()? {
                Ok(())
            } else {
                Err(Error::internal(
                    "applyAppearance returned false".to_string(),
                ))
            }
        })
    }

    fn clear_lxapp_appearance(&self, appid: &str) {
        let Ok(lxapp_class) = super::get_cached_class(super::CachedClass::LxApp) else {
            return;
        };
        let _ = super::with_env(|env| {
            let appid = env.new_string(appid)?;
            env.call_static_method(
                lxapp_class,
                jni_str!("clearAppearance"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&appid)],
            )
            .map(|_| ())
        });
    }
}

impl NativeLaunchFace for Platform {
    fn lift_launch_face(&self, handoff: LaunchHandoff) {
        let Ok(lxapp_class) = super::get_cached_class(super::CachedClass::LxApp) else {
            return;
        };
        let _ = super::with_env(|env| match &handoff {
            LaunchHandoff::Reveal => env
                .call_static_method(
                    lxapp_class,
                    jni_str!("onHomeFirstReady"),
                    jni_sig!("()V"),
                    &[],
                )
                .map(|_| ()),
            LaunchHandoff::Campaign { image, duration } => {
                let path = env.new_string(image.to_string_lossy())?;
                let duration_ms = i32::try_from(duration.as_millis()).unwrap_or(i32::MAX);
                env.call_static_method(
                    lxapp_class,
                    jni_str!("showSplashCampaign"),
                    jni_sig!("(Ljava/lang/String;I)V"),
                    &[JValue::Object(&path), JValue::Int(duration_ms)],
                )
                .map(|_| ())
            }
        });
    }
}

impl NativeChrome for Platform {
    async fn measure_page_chrome_capsule(&self, appid: String) -> Result<Option<String>, Error> {
        let payload = crate::rt::native_call_with(
            |callback_id| {
                let capsule_class: &JClass =
                    super::get_cached_class(super::CachedClass::LxAppCapsule)
                        .map_err(|error| Error::internal(error.to_string()))?;
                super::with_env(|env| -> Result<(), Error> {
                    let appid = env.new_string(&appid)?;
                    env.call_static_method(
                        capsule_class,
                        jni_str!("getCapsuleRect"),
                        jni_sig!("(JLjava/lang/String;)V"),
                        &[JValue::Long(callback_id as jlong), JValue::Object(&appid)],
                    )?;
                    Ok(())
                })
            },
            chrome_callback_error,
        )
        .await?;
        Ok((payload != "null").then_some(payload))
    }

    async fn measure_page_chrome_tabbar_inset(&self, appid: String) -> Result<Option<f64>, Error> {
        let payload = crate::rt::native_call_with(
            |callback_id| {
                let capsule_class: &JClass =
                    super::get_cached_class(super::CachedClass::LxAppCapsule)
                        .map_err(|error| Error::internal(error.to_string()))?;
                super::with_env(|env| -> Result<(), Error> {
                    let appid = env.new_string(&appid)?;
                    env.call_static_method(
                        capsule_class,
                        jni_str!("getImmersiveTabBarInset"),
                        jni_sig!("(JLjava/lang/String;)V"),
                        &[JValue::Long(callback_id as jlong), JValue::Object(&appid)],
                    )?;
                    Ok(())
                })
            },
            chrome_callback_error,
        )
        .await?;
        if payload == "null" {
            return Ok(None);
        }
        Ok(payload.trim().parse::<f64>().ok())
    }

    fn update_navbar_ui(&self, appid: String) -> Result<(), Error> {
        let lxapp_class: &JClass = super::get_cached_class(super::CachedClass::LxApp)
            .map_err(|e| Error::internal(e.to_string()))?;

        super::with_env(|env| -> Result<(), Error> {
            let appid_jstring = env.new_string(&appid)?;
            let result = env.call_static_method(
                lxapp_class,
                jni_str!("updateNavBarUI"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&appid_jstring)],
            )?;
            // The Kotlin side answers false only when no activity is hosting
            // this appid; every other outcome is posted to the UI thread.
            if result.z()? {
                Ok(())
            } else {
                Err(presenter_unavailable())
            }
        })
        .map_err(|e| match e {
            e if is_presenter_unavailable(&e) => e,
            e => Error::internal(format!(
                "Failed to update NavigationBar UI for appId: {}: {}",
                appid, e
            )),
        })
    }

    fn update_tabbar_ui(&self, appid: String) -> Result<(), Error> {
        let lxapp_class: &JClass = super::get_cached_class(super::CachedClass::LxApp)
            .map_err(|e| Error::internal(e.to_string()))?;

        super::with_env(|env| -> Result<(), Error> {
            let appid_jstring = env.new_string(&appid)?;
            let result = env.call_static_method(
                lxapp_class,
                jni_str!("updateTabBarUI"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&appid_jstring)],
            )?;
            // False only when no activity hosts this appid yet; it reads the state when it mounts.
            if result.z()? {
                Ok(())
            } else {
                Err(presenter_unavailable())
            }
        })
        .map_err(|e| match e {
            e if is_presenter_unavailable(&e) => e,
            e => Error::internal(format!(
                "Failed to update TabBar UI for appId: {}: {}",
                appid, e
            )),
        })
    }

    async fn update_tabbar_ui_async(&self, appid: String) -> Result<(), Error> {
        crate::rt::native_call_ui_with(
            |callback_id| {
                let lxapp_class: &JClass = super::get_cached_class(super::CachedClass::LxApp)
                    .map_err(|e| Error::internal(e.to_string()))?;

                super::with_env(|env| -> Result<(), Error> {
                    let appid_jstring = env.new_string(&appid)?;
                    env.call_static_method(
                        lxapp_class,
                        jni_str!("updateTabBarUIAsync"),
                        jni_sig!("(JLjava/lang/String;)V"),
                        &[
                            JValue::Long(callback_id as jlong),
                            JValue::Object(&appid_jstring),
                        ],
                    )?;
                    Ok(())
                })
                .map_err(|e| {
                    Error::internal(format!(
                        "Failed to update TabBar UI for appId: {}: {}",
                        appid, e
                    ))
                })
            },
            chrome_callback_error,
        )
        .await
    }

    async fn apply_page_chrome_revision(&self, appid: String, _revision: u64) -> Result<(), Error> {
        self.update_navbar_ui(appid.clone())?;
        self.update_tabbar_ui_async(appid).await
    }

    fn update_orientation_ui(&self, appid: String) -> Result<(), Error> {
        let lxapp_class: &JClass = super::get_cached_class(super::CachedClass::LxApp)
            .map_err(|e| Error::internal(e.to_string()))?;

        super::with_env(|env| -> Result<(), Error> {
            let appid_jstring = env.new_string(&appid)?;
            let result = env.call_static_method(
                lxapp_class,
                jni_str!("updateOrientationUI"),
                jni_sig!("(Ljava/lang/String;)Z"),
                &[JValue::Object(&appid_jstring)],
            )?;
            if result.z()? {
                Ok(())
            } else {
                Err(Error::internal(
                    "updateOrientationUI returned false".to_string(),
                ))
            }
        })
        .map_err(|e| {
            Error::internal(format!(
                "Failed to update orientation UI for appId: {}: {}",
                appid, e
            ))
        })
    }
}
