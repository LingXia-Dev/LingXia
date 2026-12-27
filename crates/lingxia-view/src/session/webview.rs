//! `<webview>` event delivery into the View runtime, and the page's commands out of it.
use super::ViewSession;
use crate::engine::{JSContext, JSFunc};
use crate::scene::webview::WebViewCommand;
use std::cell::RefCell;
use std::rc::Rc;

/// What the page asked of its handles (`webSession`) since the last job.
pub(super) type Commands = Rc<RefCell<Vec<(String, WebViewCommand)>>>;

/// `__lingxiaWebViewCommand(session, op)`, behind `webView.reload()` and `webView.goBack()`.
pub(super) fn install(context: &JSContext, commands: &Commands) -> Result<(), String> {
    let commands = Rc::clone(commands);
    let command = JSFunc::new(context, move |session: String, op: String| {
        let command = match op.as_str() {
            "reload" => WebViewCommand::Reload,
            "back" => WebViewCommand::GoBack,
            _ => return,
        };
        commands.borrow_mut().push((session, command));
    })
    .map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaWebViewCommand", command)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

impl ViewSession {
    pub(crate) fn webview_scope(&self) -> u64 {
        self.renderer.webviews.scope()
    }

    /// What the page asked of its `<webview>`s since the last call, by `web_id`.
    pub fn take_webview_commands(&self) -> Vec<(String, WebViewCommand)> {
        self.web_commands
            .take()
            .into_iter()
            .filter_map(|(session, command)| {
                let web_id = self.renderer.webviews.shown(&session)?;
                Some((web_id.to_owned(), command))
            })
            .collect()
    }

    /// The document `key` showed left the screen: its picture goes with it.
    pub fn forget_web_picture(&mut self, key: &str) {
        self.images.remove(&crate::scene::webview::picture_src(key));
    }

    /// Delivers batched `<webview>` events (`(web_id, events)`) to every mounted `<webview>`
    /// node of `web_id` that registered `onWebEvent`. Returns `true` when any callback ran or
    /// invalidated the page.
    pub fn dispatch_webview_events(
        &mut self,
        batches: &[(String, Vec<serde_json::Value>)],
    ) -> Result<bool, String> {
        let generation = self.generation;
        let targets: Vec<(u64, Vec<serde_json::Value>)> = {
            let Some(retained) = &self.retained else {
                return Ok(false);
            };
            let mut list = Vec::new();
            for (web_id, events) in batches {
                if events.is_empty() {
                    continue;
                }
                for handle in retained.nodes.iter().filter_map(|node| {
                    node.webview
                        .as_ref()
                        .filter(|wv| wv.web_id == *web_id)
                        .and_then(|wv| wv.on_event)
                        .filter(|handle| *handle != 0)
                }) {
                    list.push((handle, events.clone()));
                }
            }
            list
        };
        let mut changed = false;
        for (handle, events) in targets {
            let payload = serde_json::json!({ "events": events }).to_string();
            changed |= self.text_event(generation, handle, &payload)?;
        }
        Ok(changed)
    }
}
