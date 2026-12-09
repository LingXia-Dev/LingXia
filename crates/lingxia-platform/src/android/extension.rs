//! Delivers native extension calls, and their cancels, to `com.lingxia.app.NativeExtensions`.

use super::{CachedClass, get_cached_class, with_env};
use crate::extension_channel::{PlatformCall, PlatformFailure};
use jni::Env;
use jni::errors::Error as JniError;
use jni::objects::{JClass, JValue};
use jni::sys::jlong;
use jni::{jni_sig, jni_str};

pub(crate) fn deliver_extension_call(call: PlatformCall) -> Result<(), PlatformFailure> {
    let class = get_cached_class(CachedClass::NativeExtensions)
        .map_err(|err| PlatformFailure::new("E_NOT_SUPPORTED", err))?;
    let delivered = with_env(|env| {
        let sent = send(env, class.as_ref(), &call);
        // Any step may throw, string creation included; nothing may stay pending on this thread.
        if env.exception_check() {
            env.exception_clear();
            return Ok(false);
        }
        sent.map(|()| true)
    });
    match delivered {
        Ok(true) => Ok(()),
        Ok(false) => Err(PlatformFailure::new(
            "E_INTERNAL",
            format!(
                "{}.{} threw while being delivered",
                call.extension, call.method
            ),
        )),
        Err(err) => Err(PlatformFailure::new(
            "E_INTERNAL",
            format!("deliver {}.{}: {err}", call.extension, call.method),
        )),
    }
}

fn send(env: &mut Env, class: &JClass, call: &PlatformCall) -> Result<(), JniError> {
    let extension = env.new_string(&call.extension)?;
    let method = env.new_string(&call.method)?;
    let payload = env.new_string(&call.payload)?;
    env.call_static_method(
        class,
        jni_str!("call"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;J)V"),
        &[
            JValue::Object(&extension),
            JValue::Object(&method),
            JValue::Object(&payload),
            JValue::Long(call.call_id as jlong),
        ],
    )?;
    Ok(())
}

/// Tells the registry the call's Rust side is gone; nothing to answer if it fails.
pub(crate) fn cancel_extension_call(call_id: u64) {
    let Ok(class) = get_cached_class(CachedClass::NativeExtensions) else {
        return;
    };
    let sent = with_env(|env| {
        let class: &JClass = class.as_ref();
        let sent = env
            .call_static_method(
                class,
                jni_str!("cancel"),
                jni_sig!("(J)V"),
                &[JValue::Long(call_id as jlong)],
            )
            .map(drop);
        if env.exception_check() {
            env.exception_clear();
        }
        sent
    });
    if let Err(err) = sent {
        log::warn!("cancel native extension call {call_id}: {err}");
    }
}
