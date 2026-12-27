use super::app::Platform;
use crate::traits::ui::{
    ManagedSurfaceFuture, ManagedSurfaceProviderDestroyRequest, ManagedSurfaceProviderRequest,
    NativeSurfaces, SurfaceKind, SurfaceRequest,
};
use jni::objects::{JClass, JObject, JValue};
use jni::{jni_sig, jni_str};
use lingxia_error::Error;
use lingxia_surface::LayoutPresentationPlan;
use lingxia_surface::WebTag;

impl NativeSurfaces for Platform {
    fn present_layout(&self, window_id: &str, plan: &LayoutPresentationPlan) -> Result<(), Error> {
        let surface_class: &JClass = super::get_cached_class(super::CachedClass::LxAppSurface)
            .map_err(|e| Error::internal(e.to_string()))?;
        let plan_json = serde_json::to_string(plan)
            .map_err(|e| Error::internal(format!("failed to serialize layout plan: {e}")))?;

        super::with_env(|env| -> Result<(), Error> {
            let window_id = env.new_string(window_id)?;
            let plan_json = env.new_string(&plan_json)?;
            let ok = env
                .call_static_method(
                    surface_class,
                    jni_str!("presentLayout"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Z"),
                    &[
                        JValue::Object(&JObject::from(window_id)),
                        JValue::Object(&JObject::from(plan_json)),
                    ],
                )?
                .z()?;
            if ok {
                Ok(())
            } else {
                Err(Error::internal("Failed to present layout".to_string()))
            }
        })
        .map_err(|e| Error::internal(format!("Failed to present layout: {e}")))
    }

    fn present_surface(&self, request: SurfaceRequest) -> Result<(), Error> {
        if request.kind == SurfaceKind::Window {
            return Err(Error::not_supported(
                "a window placement is not supported on this platform".to_string(),
            ));
        }

        let surface_class: &JClass = super::get_cached_class(super::CachedClass::LxAppSurface)
            .map_err(|e| Error::internal(e.to_string()))?;

        super::with_env(|env| -> Result<(), Error> {
            let id = env.new_string(&request.id)?;
            let app_id = env.new_string(&request.app_id)?;
            let webtag = WebTag::from(request.content.webtag());
            let page_instance_id = env.new_string(webtag.page_instance_id().unwrap_or(""))?;
            let webtag = env.new_string(webtag.key())?;
            let url = env.new_string(request.content.url())?;

            let ok = env
                .call_static_method(
                    surface_class,
                    jni_str!("present"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;JILjava/lang/String;Ljava/lang/String;Ljava/lang/String;IDDDDIIZZZZZ)Z"),
                    &[
                        JValue::Object(&JObject::from(id)),
                        JValue::Object(&JObject::from(app_id)),
                        JValue::Long(request.owner_session_id as i64),
                        JValue::Int(request.content.kind() as i32),
                        JValue::Object(&JObject::from(webtag)),
                        JValue::Object(&JObject::from(page_instance_id)),
                        JValue::Object(&JObject::from(url)),
                        JValue::Int(request.kind as i32),
                        JValue::Double(request.width),
                        JValue::Double(request.height),
                        JValue::Double(request.width_ratio),
                        JValue::Double(request.height_ratio),
                        JValue::Int(request.position as i32),
                        JValue::Int(request.role as i32),
                        JValue::Bool(request.interaction.close_button),
                        JValue::Bool(
                            request.interaction.dismiss
                                == lingxia_surface::FloatDismiss::TapOutside,
                        ),
                        JValue::Bool(request.interaction.modal),
                        JValue::Bool(request.ephemeral_web_data),
                        JValue::Bool(request.url_callback),
                    ],
                )?
                .z()?;
            if ok {
                Ok(())
            } else {
                Err(Error::internal(format!(
                    "Failed to present surface: id={}, appid={}, content={:?}",
                    request.id,
                    request.app_id,
                    request.content.kind()
                )))
            }
        })
        .map_err(|e| Error::internal(format!("Failed to present surface: {e}")))
    }

    fn close_surface(&self, app_id: &str, id: &str, reason: &str) -> Result<(), Error> {
        let surface_class: &JClass = super::get_cached_class(super::CachedClass::LxAppSurface)
            .map_err(|e| Error::internal(e.to_string()))?;

        super::with_env(|env| -> Result<(), Error> {
            let id = env.new_string(id)?;
            let app_id = env.new_string(app_id)?;
            let reason = env.new_string(reason)?;
            let ok = env
                .call_static_method(
                    surface_class,
                    jni_str!("close"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z"),
                    &[
                        JValue::Object(&JObject::from(id)),
                        JValue::Object(&JObject::from(app_id)),
                        JValue::Object(&JObject::from(reason)),
                    ],
                )?
                .z()?;
            if ok {
                Ok(())
            } else {
                Err(Error::internal("Failed to close surface".to_string()))
            }
        })
        .map_err(|e| Error::internal(format!("Failed to close surface: {e}")))
    }

    fn show_surface(&self, app_id: &str, id: &str) -> Result<(), Error> {
        let surface_class: &JClass = super::get_cached_class(super::CachedClass::LxAppSurface)
            .map_err(|e| Error::internal(e.to_string()))?;
        super::with_env(|env| -> Result<(), Error> {
            let id = env.new_string(id)?;
            let app_id = env.new_string(app_id)?;
            let ok = env
                .call_static_method(
                    surface_class,
                    jni_str!("show"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Z"),
                    &[
                        JValue::Object(&JObject::from(id)),
                        JValue::Object(&JObject::from(app_id)),
                    ],
                )?
                .z()?;
            if ok {
                Ok(())
            } else {
                Err(Error::internal("Failed to show surface".to_string()))
            }
        })
        .map_err(|e| Error::internal(format!("Failed to show surface: {e}")))
    }

    fn hide_surface(&self, app_id: &str, id: &str) -> Result<(), Error> {
        let surface_class: &JClass = super::get_cached_class(super::CachedClass::LxAppSurface)
            .map_err(|e| Error::internal(e.to_string()))?;
        super::with_env(|env| -> Result<(), Error> {
            let id = env.new_string(id)?;
            let app_id = env.new_string(app_id)?;
            let ok = env
                .call_static_method(
                    surface_class,
                    jni_str!("hide"),
                    jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Z"),
                    &[
                        JValue::Object(&JObject::from(id)),
                        JValue::Object(&JObject::from(app_id)),
                    ],
                )?
                .z()?;
            if ok {
                Ok(())
            } else {
                Err(Error::internal("Failed to hide surface".to_string()))
            }
        })
        .map_err(|e| Error::internal(format!("Failed to hide surface: {e}")))
    }

    fn ensure_managed_surface_provider(
        &self,
        request: ManagedSurfaceProviderRequest,
    ) -> ManagedSurfaceFuture {
        Box::pin(async move {
            let app_id = crate::declared_panel::lxapp_of(
                &request.surface_id,
                &request.provider,
                request.role,
            )?;
            let edge = request.edge.unwrap_or_default();
            let surface_class: &JClass = super::get_cached_class(super::CachedClass::LxAppSurface)
                .map_err(|e| Error::internal(e.to_string()))?;
            let opened = super::with_env(|env| -> Result<bool, Error> {
                let surface_id = env.new_string(&request.surface_id)?;
                let app_id = env.new_string(&app_id)?;
                let edge = env.new_string(&edge)?;
                Ok(env
                    .call_static_method(
                        surface_class,
                        jni_str!("openManagedPanel"),
                        jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z"),
                        &[
                            JValue::Object(&JObject::from(surface_id)),
                            JValue::Object(&JObject::from(app_id)),
                            JValue::Object(&JObject::from(edge)),
                        ],
                    )?
                    .z()?)
            })
            .map_err(|e| Error::internal(format!("Failed to open managed panel: {e}")))?;
            if opened {
                Ok(())
            } else {
                Err(Error::not_found(format!(
                    "cannot open managed surface: {}",
                    request.surface_id
                )))
            }
        })
    }

    fn destroy_managed_surface_provider(
        &self,
        request: ManagedSurfaceProviderDestroyRequest,
    ) -> ManagedSurfaceFuture {
        Box::pin(async move {
            crate::declared_panel::lxapp_of(&request.surface_id, &request.provider, None)?;
            let surface_class: &JClass = super::get_cached_class(super::CachedClass::LxAppSurface)
                .map_err(|e| Error::internal(e.to_string()))?;
            let closed = super::with_env(|env| -> Result<bool, Error> {
                let surface_id = env.new_string(&request.surface_id)?;
                Ok(env
                    .call_static_method(
                        surface_class,
                        jni_str!("closeManagedPanel"),
                        jni_sig!("(Ljava/lang/String;)Z"),
                        &[JValue::Object(&JObject::from(surface_id))],
                    )?
                    .z()?)
            })
            .map_err(|e| Error::internal(format!("Failed to close managed panel: {e}")))?;
            if closed {
                Ok(())
            } else {
                Err(Error::not_found(format!(
                    "cannot destroy managed surface: {}",
                    request.surface_id
                )))
            }
        })
    }
}
