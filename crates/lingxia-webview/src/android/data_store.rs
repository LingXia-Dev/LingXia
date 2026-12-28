//! Clears the website data of Android's default profile.
use super::jni_env::{get_lingxia_webview_class, with_env};
use crate::WebViewError;
use jni::objects::{JObject, JString, JValue};
use jni::sys::jlong;
use jni::{EnvUnowned, errors::ThrowRuntimeExAndDefault, jni_sig, jni_str};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::time::timeout;

const CLEAR_TIMEOUT: Duration = Duration::from_secs(15);

type Answer = Result<(), String>;

static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
static WAITING: Mutex<BTreeMap<u64, oneshot::Sender<Answer>>> = Mutex::new(BTreeMap::new());

fn waiting<T>(work: impl FnOnce(&mut BTreeMap<u64, oneshot::Sender<Answer>>) -> T) -> T {
    work(&mut WAITING.lock().unwrap_or_else(|p| p.into_inner()))
}

/// Clears the HTTP cache, or with `site_data` the cookies and web storage.
pub(crate) async fn clear_shared_data(site_data: bool) -> Result<(), WebViewError> {
    let request = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
    let (sender, answer) = oneshot::channel();
    waiting(|waiting| waiting.insert(request, sender));
    let result = match ask(site_data, request) {
        Ok(()) => match timeout(CLEAR_TIMEOUT, answer).await {
            Ok(answer) => answer.unwrap_or_else(|_| Err("canceled".to_string())),
            Err(_) => Err("timed out".to_string()),
        },
        Err(error) => Err(error),
    };
    waiting(|waiting| waiting.remove(&request));
    result.map_err(|error| WebViewError::WebView(format!("clearing website data: {error}")))
}

fn ask(site_data: bool, request: u64) -> Answer {
    with_env(|env| -> Result<(), Box<dyn std::error::Error>> {
        let class = get_lingxia_webview_class().ok_or("LingXiaWebView class not cached")?;
        env.call_static_method(
            class,
            jni_str!("clearSharedData"),
            jni_sig!("(ZJ)V"),
            &[JValue::Bool(site_data), (request as i64).into()],
        )?;
        Ok(())
    })
    .map_err(|error| format!("{error:?}"))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_lingxia_webview_LingXiaWebView_notifySharedDataCleared(
    mut env: EnvUnowned,
    _class: JObject,
    request: jlong,
    error: JString,
) {
    env.with_env(|env| -> Result<(), jni::errors::Error> {
        let answer = if error.is_null() {
            Ok(())
        } else {
            Err(error.try_to_string(env)?)
        };
        if let Some(sender) = waiting(|waiting| waiting.remove(&(request as u64))) {
            let _ = sender.send(answer);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
