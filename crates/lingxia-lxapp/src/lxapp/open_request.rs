//! What is asked of an lxapp that is open already: a page opens in its stack by itself.

use super::{LxApp, PAGE_STACK_MAX, PageTarget};
use crate::nav_queue::Admission;
use crate::page::NavigationType;

impl LxApp {
    /// Opens the page an open asked for, after the lxapp is in front.
    pub(crate) fn open_asked_page(&self) {
        let asked = self.state.lock().unwrap().asked_page.take();
        let Some(url) = asked else {
            return;
        };
        let app = self.clone_arc();
        std::mem::drop(crate::executor::spawn(async move {
            // A host that is told what to present inside the open would present over the page.
            drop(
                app.presentation_open_lock
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            );
            let mut ticket = match app.nav_queue.admit(&format!("asked:{url}")) {
                Admission::Run(ticket) => ticket,
                Admission::Join(_) => return,
                Admission::Full => {
                    crate::warn!("{url} did not open: too many navigations are waiting")
                        .with_appid(app.appid.clone());
                    return;
                }
            };
            ticket.turn().await;
            if let Err(error) = app.go_to_asked(&url) {
                crate::error!("{url} did not open: {error}").with_appid(app.appid.clone());
            }
        }));
    }

    /// Back to the page that shows `url` with the same params, wherever it is in the stack; else
    /// on top, in the place of the top page when the stack is full. A tab is switched to.
    fn go_to_asked(&self, url: &str) -> Result<(), lingxia_error::Error> {
        let asked = self.resolve_page_target(&PageTarget::Path(url.to_string()), None)?;
        let params = crate::startup::parse_query_string(&asked.query)?;
        let _ = self.cancel_active_plugin_flow_for_host_nav()?;
        let current = self.current_page()?;
        if self
            .get_tabbar()
            .is_some_and(|tabbar| tabbar.is_tabbar_page(&asked.path))
        {
            let no_params = params.as_object().is_none_or(|params| params.is_empty());
            if current.path() != asked.path || !no_params {
                current.navigate_to_url(url, NavigationType::SwitchTab)?;
            }
            return Ok(());
        }
        let pages = self.get_page_stack_pages();
        let open = pages
            .iter()
            .rev()
            .position(|page| page.path() == asked.path && page.automation_state().query == params);
        match open {
            Some(0) => {}
            Some(depth) => current.navigate_back(depth as u32)?,
            None => {
                let full = pages.len() >= PAGE_STACK_MAX;
                let way = match full {
                    true => NavigationType::Replace,
                    false => NavigationType::Forward,
                };
                current.navigate_to_url(url, way)?;
            }
        }
        Ok(())
    }
}
