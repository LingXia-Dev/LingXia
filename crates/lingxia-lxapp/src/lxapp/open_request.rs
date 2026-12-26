//! What an open asks of an lxapp: `App.onOpen` hears it before the page it names opens.

use super::{LxApp, LxAppSessionStatus, PAGE_STACK_MAX, PageTarget};
use crate::lifecycle::AppServiceEvent;
use crate::nav_queue::Admission;
use crate::page::NavigationType;
use crate::startup::LxAppStartupOptions;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::time;

/// A page, params or a link asked of an lxapp.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ask {
    /// The page's path; a link and params can come without one.
    path: Option<String>,
    query: String,
    link: Option<String>,
}

impl Ask {
    fn url(&self) -> Option<String> {
        let path = self.path.as_ref()?;
        Some(match self.query.is_empty() {
            true => path.clone(),
            false => format!("{path}?{}", self.query),
        })
    }

    pub(crate) fn names_page(&self) -> bool {
        self.path.is_some()
    }

    /// For App.js: the `request` its hooks read, and the URL the page asked for opens by.
    pub(crate) fn to_wire(&self, app: &LxApp) -> Value {
        let params = crate::startup::parse_query_string(&self.query)
            .unwrap_or_else(|_| Value::Object(Default::default()));
        let link = self.link.as_ref().map(|url| {
            json!({ "url": url, "path": self.path.clone().unwrap_or_default(), "query": params })
        });
        let page = self.path.as_deref().and_then(|path| app.page_name(path));
        json!({
            "request": { "link": link, "page": page, "params": params },
            "asked": self.url(),
        })
    }
}

impl LxApp {
    /// What `options` ask for; `None` when they only bring the lxapp up.
    pub(crate) fn ask_of(
        &self,
        options: &LxAppStartupOptions,
    ) -> Result<Option<Ask>, lingxia_error::Error> {
        if options.start_only {
            return Ok(None);
        }
        let link = (!options.link_url.is_empty()).then(|| options.link_url.clone());
        if options.page.is_some() || !options.path.is_empty() {
            let route = self.resolve_entry_route(&options.resolved_url(self)?);
            return Ok(Some(Ask {
                path: Some(route.internal_path()),
                query: route.query.unwrap_or_default(),
                link,
            }));
        }
        let asks = link.is_some() || !options.query.is_empty();
        Ok(asks.then(|| Ask {
            path: None,
            query: options.query.clone(),
            link,
        }))
    }

    /// The host shows a page of this open lxapp that is nowhere on its stack: host code opened
    /// the lxapp at it by itself.
    pub(crate) fn ask_by_host(&self, url: &str) {
        let route = self.resolve_entry_route(url);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.asked.get_or_insert(Ask {
            path: Some(route.internal_path()),
            query: route.query.unwrap_or_default(),
            link: None,
        });
    }

    fn page_name(&self, path: &str) -> Option<String> {
        let mut entries = self.runtime_info().page_entries.into_iter();
        entries
            .find(|entry| crate::startup::page_paths_match(&entry.path, path))
            .map(|entry| entry.name)
            .filter(|name| !name.is_empty())
    }

    /// Hands what was asked of this open lxapp to its `onOpen`; without one it opens at once.
    /// The lxapp comes forward meanwhile, as it is.
    pub(crate) fn tell_asked(&self) {
        let asked = self
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .asked
            .take();
        let Some(ask) = asked else {
            return;
        };
        if !self.logic_enabled() || self.has_on_open() == Some(false) {
            self.open_asked(ask.url());
            return;
        }
        let wire = ask.to_wire(self).to_string();
        if let Err(error) = self.appservice_notify(AppServiceEvent::OnOpen, Some(wire)) {
            crate::error!("App.onOpen was not told of an open: {error}")
                .with_appid(self.appid.clone());
        }
    }

    /// Opens the page asked for, once the lxapp is in front.
    pub(crate) fn open_asked(&self, url: Option<String>) {
        let Some(url) = url else {
            if self.has_on_open() != Some(true) && crate::is_dev_session() {
                crate::warn!(
                    "it was opened with a link or params but no page, and lxapp.ts has no `onOpen` to hear them"
                )
                .with_appid(self.appid.clone());
            }
            return;
        };
        let app = self.clone_arc();
        std::mem::drop(crate::executor::spawn(async move {
            if !app.takes_pages().await {
                return;
            }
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

    /// Waits until a page may open over the first one; `false` when the lxapp closed instead. A
    /// host that is told what to present inside an open would present over the page.
    pub(crate) async fn takes_pages(self: &Arc<Self>) -> bool {
        const STEP: Duration = Duration::from_millis(10);
        const BOUND: Duration = Duration::from_secs(10);
        let opens = async {
            loop {
                let presenting = matches!(
                    self.presentation_open_lock.try_lock(),
                    Err(std::sync::TryLockError::WouldBlock)
                );
                match self.status() {
                    LxAppSessionStatus::Opened if !presenting && self.open_told() => return true,
                    LxAppSessionStatus::Opened | LxAppSessionStatus::Opening => {}
                    _ if presenting => {}
                    _ => return false,
                }
                time::sleep(STEP).await;
            }
        };
        time::timeout(BOUND, opens).await.unwrap_or(false)
    }

    /// The open of this session was told, or waits until somebody can see it.
    fn open_told(&self) -> bool {
        self.open_shown.load(Ordering::SeqCst) || self.held_show().is_some()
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
