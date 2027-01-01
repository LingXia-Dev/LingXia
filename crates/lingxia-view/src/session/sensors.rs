//! The host supplies both identities. The script sees only keys local to this isolate.
use crate::engine::{JSContext, JSFunc};
use std::sync::{Arc, Mutex, OnceLock};

pub type Port = Box<dyn FnMut(&str, u64, &str) -> String + Send>;
type Factory = fn(i64, u64) -> Result<Port, &'static str>;
static FACTORY: OnceLock<Factory> = OnceLock::new();
pub fn install_factory(factory: Factory) {
    let _ = FACTORY.set(factory);
}

#[derive(Default)]
pub(super) struct Link {
    owner: Option<(i64, u64)>,
    port: Option<Port>,
}
impl Link {
    pub(super) fn bind(&mut self, owner: Option<(i64, u64)>) {
        if owner != self.owner {
            self.port = None;
            self.owner = owner;
        }
    }
    fn call(&mut self, op: &str, key: u64, options: &str) -> String {
        if op == "open" {
            let request = serde_json::from_str::<serde_json::Value>(options).ok();
            if !matches!(
                request.as_ref().and_then(|r| r["kind"].as_str()),
                Some("motion" | "compass")
            ) {
                return r#"{"error":"E_INVALID_ARG"}"#.into();
            }
        } else if !matches!(op, "poll" | "close") {
            return r#"{"error":"E_INVALID_ARG"}"#.into();
        }
        let Some(factory) = FACTORY.get() else {
            return r#"{"error":"E_NOT_SUPPORTED"}"#.into();
        };
        let Some((token, generation)) = self.owner else {
            return r#"{"error":"E_ABORT"}"#.into();
        };
        if self.port.is_none() && op == "open" {
            match factory(token, generation) {
                Ok(port) => self.port = Some(port),
                // This View is on screen, so the page is still connecting, not paused.
                Err("E_ABORT") => return r#"{"pending":true}"#.into(),
                Err(code) => return serde_json::json!({"error":code}).to_string(),
            }
        }
        let Some(port) = self.port.as_mut() else {
            return r#"{"error":"E_ABORT"}"#.into();
        };
        port(op, key, options)
    }
}
pub(super) fn install(context: &JSContext, link: Arc<Mutex<Link>>) -> Result<(), String> {
    let sensor = JSFunc::new(context, move |op: String, key: f64, options: String| {
        link.lock()
            .unwrap_or_else(|p| p.into_inner())
            .call(&op, key as u64, &options)
    })
    .map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaSensor", sensor)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_still_connecting_is_pending_and_a_hidden_one_is_paused() {
        install_factory(|_, generation| {
            Err(if generation == 0 {
                "E_ABORT"
            } else {
                "E_PERMISSION_DENIED"
            })
        });
        let mut link = Link::default();
        let mut open = |owner| {
            link.bind(owner);
            link.call("open", 0, r#"{"kind":"compass"}"#)
        };
        assert_eq!(open(None), r#"{"error":"E_ABORT"}"#);
        assert_eq!(open(Some((1, 0))), r#"{"pending":true}"#);
        assert_eq!(open(Some((1, 1))), r#"{"error":"E_PERMISSION_DENIED"}"#);
    }
}
