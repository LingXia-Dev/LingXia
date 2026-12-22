use jni::objects::{JClass, JObject, JString, JValue};
use jni::{jni_sig, jni_str};

use crate::traits::UserChoice;
use crate::traits::clipboard::{
    Clipboard, ClipboardContents, ClipboardKind, ClipboardRead, ClipboardWrite, parse_native_reply,
};

use super::{Platform, with_env};
use lingxia_error::Error;

fn read_jni_string(env: &mut jni::Env, obj: JObject<'_>) -> Result<String, Error> {
    if obj.is_null() {
        return Err(Error::internal(
            "Android clipboard returned null".to_string(),
        ));
    }
    let value = unsafe { JString::from_raw(env, obj.into_raw() as _) };
    value
        .try_to_string(env)
        .map_err(|e| Error::internal(e.to_string()))
}

fn call_write_or_read(method_write: bool, kind: &str, payload: &str) -> Result<String, Error> {
    with_env(|env| -> Result<String, Error> {
        let class: &JClass = super::get_cached_class(super::CachedClass::LxAppClipboard)
            .map_err(|e| Error::internal(e.to_string()))?;
        let kind_j = env.new_string(kind)?;
        let payload_j = env.new_string(payload)?;
        let result = if method_write {
            env.call_static_method(
                class,
                jni_str!("write"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                &[JValue::Object(&kind_j), JValue::Object(&payload_j)],
            )?
        } else {
            env.call_static_method(
                class,
                jni_str!("read"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                &[JValue::Object(&kind_j), JValue::Object(&payload_j)],
            )?
        };
        if env.exception_check() {
            env.exception_clear();
            return Err(Error::internal(
                "Android clipboard JNI call threw an exception".to_string(),
            ));
        }
        read_jni_string(env, result.l()?)
    })
    .map_err(|e| Error::internal(format!("Failed to call Android clipboard: {e}")))
}

fn call_clear_or_types(clear: bool) -> Result<String, Error> {
    with_env(|env| -> Result<String, Error> {
        let class: &JClass = super::get_cached_class(super::CachedClass::LxAppClipboard)
            .map_err(|e| Error::internal(e.to_string()))?;
        let result = if clear {
            env.call_static_method(
                class,
                jni_str!("clear"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
        } else {
            env.call_static_method(
                class,
                jni_str!("types"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
        };
        if env.exception_check() {
            env.exception_clear();
            return Err(Error::internal(
                "Android clipboard JNI call threw an exception".to_string(),
            ));
        }
        read_jni_string(env, result.l()?)
    })
    .map_err(|e| Error::internal(format!("Failed to call Android clipboard: {e}")))
}

impl Clipboard for Platform {
    async fn write_clipboard(&self, item: ClipboardWrite) -> Result<(), Error> {
        let payload = match &item {
            ClipboardWrite::Text(text) => call_write_or_read(true, "text", text)?,
            ClipboardWrite::Image { path } => call_write_or_read(true, "image", path)?,
        };
        parse_native_reply(&payload)?.into_unit()
    }

    async fn read_clipboard(
        &self,
        request: ClipboardRead,
    ) -> Result<UserChoice<ClipboardContents>, Error> {
        let kind = request.kind.map(ClipboardKind::as_str).unwrap_or("");
        let dest = request.image_output_path.as_deref().unwrap_or("");
        let payload = call_write_or_read(false, kind, dest)?;
        parse_native_reply(&payload)?.into_contents()
    }

    async fn clear_clipboard(&self) -> Result<(), Error> {
        parse_native_reply(&call_clear_or_types(true)?)?.into_unit()
    }

    async fn clipboard_kinds(&self) -> Result<UserChoice<Vec<ClipboardKind>>, Error> {
        parse_native_reply(&call_clear_or_types(false)?)?.into_kinds()
    }
}
