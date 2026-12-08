//! `lx.automation().lxapp().system` — dev-only system dialog answer booking and
//! normalized native request recording (`t.app.system.answer` / `requests` / `clear`).

#[cfg(not(feature = "system-answer"))]
use crate::auto_err;
use crate::require_host_context;
#[cfg(feature = "system-answer")]
use crate::resolve::{js_object_to_json, json_to_js};
use rong::{
    HostError, JSContext, JSObject, JSResult, JSValue, function::Optional, js_class, js_method,
};

fn illegal_ctor() -> rong::RongJSError {
    HostError::new(rong::error::E_ILLEGAL_CONSTRUCTOR, "Use lx.automation()").into()
}

#[js_class(clone)]
pub(crate) struct JSSystemDriver {}

impl JSSystemDriver {
    pub(crate) fn new() -> Self {
        Self {}
    }
}

#[js_class(rename = "SystemDialogDriver")]
impl JSSystemDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    #[js_method]
    async fn answer(&self, ctx: JSContext, kind: String, answer: JSObject) -> JSResult<()> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            let kind = kind.trim();
            if kind.is_empty() {
                return Err(crate::error::invalid_arg(
                    "system.answer: kind must not be empty",
                ));
            }
            let raw = js_object_to_json(&answer)?;
            let parsed: lingxia_platform::system_answer::SystemDialogAnswer =
                serde_json::from_value(raw)
                    .map_err(|e| crate::error::invalid_arg(format!("system.answer: {e}")))?;
            lingxia_platform::system_answer::book(kind.to_string(), parsed);
            Ok(())
        }
        #[cfg(not(feature = "system-answer"))]
        {
            let _ = (kind, answer);
            Err(auto_err(
                "E_NOT_SUPPORTED: host was built without dev system-dialog booking",
            ))
        }
    }

    #[js_method]
    async fn requests(
        &self,
        ctx: JSContext,
        kind: Optional<String>,
        options: Optional<JSObject>,
    ) -> JSResult<JSValue> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            let clear = match options.0 {
                Some(obj) => js_object_to_json(&obj)?
                    .get("clear")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                None => false,
            };
            let list = lingxia_platform::system_answer::requests(kind.0.as_deref(), clear);
            let value =
                serde_json::to_value(list).map_err(|e| crate::error::internal(e.to_string()))?;
            json_to_js(&ctx, &value)
        }
        #[cfg(not(feature = "system-answer"))]
        {
            let _ = (kind, options);
            Err(auto_err(
                "E_NOT_SUPPORTED: host was built without dev system-dialog booking",
            ))
        }
    }

    #[js_method]
    async fn clear(&self, ctx: JSContext) -> JSResult<()> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            lingxia_platform::system_answer::clear();
            Ok(())
        }
        #[cfg(not(feature = "system-answer"))]
        {
            Err(auto_err(
                "E_NOT_SUPPORTED: host was built without dev system-dialog booking",
            ))
        }
    }
}
