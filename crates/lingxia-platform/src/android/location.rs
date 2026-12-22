//! Android platform location implementation

use crate::traits::location::Location;
use jni::objects::JValue;
use jni::sys::{JNI_FALSE, JNI_TRUE};
use jni::{jni_sig, jni_str};

use super::Platform;
use lingxia_error::Error;

impl Location for Platform {
    fn location_services_enabled(&self) -> Result<bool, Error> {
        match || -> Result<bool, Box<dyn std::error::Error>> {
            let location_class: &jni::objects::JClass =
                super::get_cached_class(super::CachedClass::LxAppLocation)?.as_ref();

            super::with_env(|env| {
                let result = env.call_static_method(
                    location_class,
                    jni_str!("isLocationEnabled"),
                    jni_sig!("()Z"),
                    &[],
                )?;
                Ok(result.z()?)
            })
        }() {
            Ok(value) => Ok(value),
            Err(e) => Err(Error::internal(format!(
                "Failed to determine location availability via JNI: {}",
                e
            ))),
        }
    }

    async fn current_location(
        &self,
        config: crate::traits::location::LocationRequest,
    ) -> Result<crate::traits::location::Position, Error> {
        crate::rt::native_call(
            |callback_id| match || -> Result<(), Box<dyn std::error::Error>> {
                let location_class: &jni::objects::JClass =
                    super::get_cached_class(super::CachedClass::LxAppLocation)?.as_ref();

                super::with_env(|env| {
                    env.call_static_method(
                        location_class,
                        jni_str!("requestLocation"),
                        jni_sig!("(JZZI)V"),
                        &[
                            JValue::Long(callback_id as i64),
                            JValue::Bool(if config.is_high_accuracy {
                                JNI_TRUE
                            } else {
                                JNI_FALSE
                            }),
                            JValue::Bool(if config.include_altitude {
                                JNI_TRUE
                            } else {
                                JNI_FALSE
                            }),
                            JValue::Int(config.effective_timeout_ms() as i32),
                        ],
                    )?;
                    Ok(())
                })
            }() {
                Ok(()) => Ok(()),
                Err(e) => Err(Error::internal(format!(
                    "Failed to request location via JNI: {}",
                    e
                ))),
            },
        )
        .await
        .and_then(|json| crate::traits::location::Position::from_native(&json))
    }
}
