use super::{CachedClass, Platform, get_cached_class, with_env};
use crate::error::PlatformError;
use crate::traits::audio::{AudioBackend, AudioDeviceCapabilities};
use jni::objects::{JClass, JValue};
use jni::{Env, jni_sig, jni_str};

/// Run one `LxAppAudio` call; a thrown Java exception is cleared here, since a
/// pending exception aborts the VM at the next JNI call.
fn with_audio<T>(
    call: impl FnOnce(&mut Env, &JClass) -> Result<T, PlatformError>,
) -> Result<T, PlatformError> {
    let class = get_cached_class(CachedClass::LxAppAudio)
        .map(|class| class.as_ref())
        .map_err(|e| PlatformError::Platform(e.to_string()))?;
    with_env(|env| -> Result<T, PlatformError> {
        let result = call(env, class);
        if env.exception_check() {
            env.exception_clear();
            return Err(PlatformError::Platform(
                "LxAppAudio threw a Java exception".to_string(),
            ));
        }
        result
    })
}

impl AudioBackend for Platform {
    fn audio_capabilities(&self) -> AudioDeviceCapabilities {
        let bits = with_audio(|env, class| {
            Ok(env
                .call_static_method(class, jni_str!("capabilities"), jni_sig!("()I"), &[])?
                .i()?)
        })
        .unwrap_or_else(|error| {
            log::warn!("audio capabilities unavailable: {error}");
            0
        });
        AudioDeviceCapabilities {
            earpiece: bits & 1 != 0,
            proximity: bits & 2 != 0,
        }
    }

    fn audio_attach(&self, event_callback_id: u64) -> Result<(), PlatformError> {
        with_audio(|env, class| {
            env.call_static_method(
                class,
                jni_str!("attach"),
                jni_sig!("(J)V"),
                &[JValue::Long(event_callback_id as i64)],
            )?;
            Ok(())
        })
    }

    fn audio_send(&self, command_json: &str) -> Result<(), PlatformError> {
        with_audio(|env, class| {
            let json = env.new_string(command_json)?;
            env.call_static_method(
                class,
                jni_str!("send"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&json)],
            )?;
            Ok(())
        })
    }
}
