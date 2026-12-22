//! `lx.automation().lxapp().system` — dev-only system dialog answers and
//! normalized native request recording (`t.app.system`).
//!
//! A booked answer is taken at the platform edge and no UI appears. A shown
//! answer (`{ shown: true }`) lets the real dialog appear and has the dev
//! session's operator answer it on screen; see [`shown`]. Every answer is
//! bound to this driver's app and, inside a host run, to the spec attempt.

#[cfg(not(feature = "system-answer"))]
use crate::auto_err;
use crate::require_host_context;
#[cfg(feature = "system-answer")]
use crate::resolve::{js_object_to_json, json_to_js};
use rong::{
    Class, HostError, JSContext, JSObject, JSResult, JSValue, function::Optional, js_class,
    js_method,
};
use std::sync::Arc;

#[cfg(feature = "system-answer")]
pub(crate) mod shown;

fn illegal_ctor() -> rong::RongJSError {
    HostError::new(rong::error::E_ILLEGAL_CONSTRUCTOR, "Use lx.automation()").into()
}

#[cfg(not(feature = "system-answer"))]
fn not_built() -> rong::RongJSError {
    auto_err("E_NOT_SUPPORTED: host was built without dev system-dialog booking")
}

/// The run's system dialog scope, on the run's JS context.
#[cfg(feature = "system-answer")]
#[derive(Clone)]
pub(crate) struct SystemScope(pub(crate) Arc<shown::SystemRunScope>);

#[cfg(feature = "system-answer")]
pub(crate) fn attach_run_scope(ctx: &JSContext, scope: Arc<shown::SystemRunScope>) {
    ctx.set_state(SystemScope(scope));
}

#[cfg(feature = "system-answer")]
fn run_scope(ctx: &JSContext) -> Option<Arc<shown::SystemRunScope>> {
    ctx.get_state::<SystemScope>().map(|scope| scope.0.clone())
}

/// `session.system.answer` from `lxdev host system answer`: a booked answer
/// for `appid` that expires. Shown answers are driven only for a test run.
#[cfg(feature = "system-answer")]
pub fn book_dev(
    appid: &str,
    kind: &str,
    answer: serde_json::Value,
    shown: bool,
) -> Result<(), String> {
    if shown {
        return Err(
            "unsupported: lxdev books answers; a shown answer is driven only inside a test run (`requires: { systemDialogs: true }`)"
                .into(),
        );
    }
    let (kind, answer) = shown::parse_booked(kind, answer).map_err(|refusal| refusal.message)?;
    lingxia_platform::system_answer::book(
        kind,
        lingxia_platform::system_answer::Owner::dev(appid),
        lingxia_platform::system_answer::Booking::Booked(answer),
    )
    .map_err(|error| error.message().to_string())?;
    Ok(())
}

#[js_class(clone)]
pub(crate) struct JSSystemDriver {
    #[cfg_attr(not(feature = "system-answer"), allow(dead_code))]
    appid: Arc<str>,
}

impl JSSystemDriver {
    pub(crate) fn new(appid: Arc<str>) -> Self {
        Self { appid }
    }

    #[cfg(feature = "system-answer")]
    fn owner(&self, ctx: &JSContext) -> JSResult<lingxia_platform::system_answer::Owner> {
        match run_scope(ctx) {
            Some(scope) => Ok(scope.owner(&self.appid)?),
            None => Ok(lingxia_platform::system_answer::Owner::dev(&*self.appid)),
        }
    }
}

#[js_class(rename = "SystemDialogDriver")]
impl JSSystemDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    /// Fixture documents the system pickers list.
    #[js_method(getter, enumerable)]
    fn documents(&self, ctx: JSContext) -> JSResult<JSObject> {
        Ok(Class::lookup::<JSSystemDocuments>(&ctx)?.instance(JSSystemDocuments {}))
    }

    #[js_method]
    async fn answer(
        &self,
        ctx: JSContext,
        kind: String,
        answer: JSObject,
        options: Optional<JSObject>,
    ) -> JSResult<()> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            let raw = js_object_to_json(&answer)?;
            let options = match options.0 {
                Some(options) => js_object_to_json(&options)?,
                None => serde_json::Value::Null,
            };
            let shown = match options.get("shown") {
                None | Some(serde_json::Value::Bool(false)) => false,
                Some(serde_json::Value::Bool(true)) => true,
                Some(_) => {
                    return Err(crate::error::invalid_arg(
                        "system.answer: `shown` must be a boolean",
                    ));
                }
            };
            if shown {
                shown::book(run_scope(&ctx).as_ref(), &self.appid, kind.trim(), raw).await?;
            } else {
                let (kind, parsed) = shown::parse_booked(kind.trim(), raw)?;
                // Refused once the attempt's answers were reclaimed.
                lingxia_platform::system_answer::book(
                    kind,
                    self.owner(&ctx)?,
                    lingxia_platform::system_answer::Booking::Booked(parsed),
                )
                .map_err(|error| crate::error::invalid_state(error.message()))?;
            }
            Ok(())
        }
        #[cfg(not(feature = "system-answer"))]
        {
            let _ = (kind, answer, options);
            Err(not_built())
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
            let owner = self.owner(&ctx)?;
            let list =
                lingxia_platform::system_answer::requests(Some(&owner), kind.0.as_deref(), clear);
            let value =
                serde_json::to_value(list).map_err(|e| crate::error::internal(e.to_string()))?;
            json_to_js(&ctx, &value)
        }
        #[cfg(not(feature = "system-answer"))]
        {
            let _ = (kind, options);
            Err(not_built())
        }
    }

    #[js_method]
    async fn clear(&self, ctx: JSContext) -> JSResult<()> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            lingxia_platform::system_answer::clear(&self.owner(&ctx)?);
            Ok(())
        }
        #[cfg(not(feature = "system-answer"))]
        {
            Err(not_built())
        }
    }
}

/// `t.app.system.documents`: fixture files the pickers list, minted by the dev
/// session for the open test and removed at its end.
#[js_class(clone)]
pub(crate) struct JSSystemDocuments {}

#[cfg(feature = "system-answer")]
fn document_of(doc: &JSObject) -> JSResult<(String, String)> {
    match (doc.get::<_, String>("id"), doc.get::<_, String>("name")) {
        (Ok(id), Ok(name)) => Ok((id, name)),
        _ => Err(crate::error::invalid_arg(
            "documents: expected a SystemDocument { id, name }",
        )),
    }
}

#[cfg(feature = "system-answer")]
fn documents_scope(ctx: &JSContext) -> JSResult<Arc<shown::SystemRunScope>> {
    run_scope(ctx).ok_or_else(|| {
        crate::error::outside_host_run(
            "system documents exist only inside a host automation run (lxdev test)",
        )
    })
}

#[js_class(rename = "SystemDocuments")]
impl JSSystemDocuments {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(illegal_ctor())
    }

    /// Resolves to `{ id, name }`.
    #[js_method]
    async fn create(&self, ctx: JSContext, name: String, text: String) -> JSResult<JSObject> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            let scope = documents_scope(&ctx)?;
            let (id, name) = shown::create_document(&scope, &name, &text).await?;
            let doc = JSObject::new(&ctx);
            doc.set("id", id)?;
            doc.set("name", name)?;
            Ok(doc)
        }
        #[cfg(not(feature = "system-answer"))]
        {
            let _ = (name, text);
            Err(not_built())
        }
    }

    #[js_method]
    async fn write(&self, ctx: JSContext, doc: JSObject, text: String) -> JSResult<()> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            let (id, name) = document_of(&doc)?;
            let scope = documents_scope(&ctx)?;
            Ok(shown::write_document(&scope, &id, &name, &text).await?)
        }
        #[cfg(not(feature = "system-answer"))]
        {
            let _ = (doc, text);
            Err(not_built())
        }
    }

    #[js_method]
    async fn remove(&self, ctx: JSContext, doc: JSObject) -> JSResult<()> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            let (id, name) = document_of(&doc)?;
            let scope = documents_scope(&ctx)?;
            Ok(shown::remove_document(&scope, &id, &name).await?)
        }
        #[cfg(not(feature = "system-answer"))]
        {
            let _ = doc;
            Err(not_built())
        }
    }
}
