//! What an open asks of an lxapp: `App.onOpen` hears it before the page it names opens.

use super::launch::{Answer, Taken};
use super::{LxApp, LxAppSessionStatus, PAGE_STACK_MAX, PageTarget};
use crate::lifecycle::AppServiceEvent;
use crate::page::NavigationType;
use crate::startup::LxAppStartupOptions;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;

/// A page, params or a link asked of an lxapp.
#[derive(Debug)]
pub(crate) struct Ask {
    /// The path of one of its own pages; a link and params can come without one.
    path: Option<String>,
    query: String,
    /// `{ url, path, query }`
    link: Option<Value>,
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
        let page = self.path.as_deref().and_then(|path| app.page_name(path));
        json!({
            "request": { "link": self.link, "page": page, "params": params },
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
        let names_page = options.page.is_some() || !options.path.is_empty();
        let url = names_page.then(|| options.resolved_url(self)).transpose()?;
        Ok(self.ask(url.as_deref(), &options.query, &options.link_url))
    }

    /// Host code opened the lxapp at `url` by itself. Returns the number of the request.
    pub(crate) fn ask_by_host(&self, url: &str) -> Option<u64> {
        let ask = self.ask(Some(url), "", "")?;
        Some(self.queue_asked(ask))
    }

    /// Request `number` opens nothing, now or later.
    pub(crate) fn withdraw_asked(&self, number: u64) {
        (self.state.lock().unwrap_or_else(|e| e.into_inner()))
            .asked
            .retain(|(queued, _)| *queued != number);
        self.launch_gate.forget(number);
    }

    /// `query` comes without a page. One that is not the lxapp's own is not asked for.
    fn ask(&self, page: Option<&str>, query: &str, link: &str) -> Option<Ask> {
        let route = page.map(|url| self.resolve_entry_route(url));
        let named = route.as_ref().map(|route| route.internal_path());
        let query = match &route {
            Some(route) => route.query.clone().unwrap_or_default(),
            None => query.to_string(),
        };
        let path = route
            .filter(|route| self.has_own_page(&route.target))
            .and(named.clone());
        if let Some(named) = named.as_ref().filter(|_| path.is_none()) {
            crate::error!("{named} is no page of this lxapp; it does not open")
                .with_appid(self.appid.clone());
        }
        let link = (!link.is_empty()).then(|| {
            let params = crate::startup::parse_query_string(&query)
                .unwrap_or_else(|_| Value::Object(Default::default()));
            json!({ "url": link, "path": named.unwrap_or_default(), "query": params })
        });
        (path.is_some() || link.is_some() || !query.is_empty()).then_some(Ask { path, query, link })
    }

    /// Keeps `ask` until the lxapp comes forward. Its number says which request came later.
    pub(crate) fn queue_asked(&self, ask: Ask) -> u64 {
        let number = self.launch_gate.number();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.asked.push((number, ask));
        number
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
        let asked = std::mem::take(&mut self.state.lock().unwrap_or_else(|e| e.into_inner()).asked);
        for (number, ask) in asked {
            if !self.logic_enabled() || self.has_on_open() == Some(false) {
                let page = ask.names_page();
                if self.launch_gate.record(number, &Answer::Asked, page) == Taken::Overtaken {
                    continue;
                }
                if page {
                    self.launch_gate.opens_asked();
                }
                self.open_asked(ask.url(), number);
                continue;
            }
            let mut wire = ask.to_wire(self);
            wire["number"] = number.into();
            let told = self.appservice_notify(AppServiceEvent::OnOpen, Some(wire.to_string()));
            if let Err(error) = told {
                self.launch_gate.forget(number);
                crate::error!("App.onOpen was not told of an open: {error}")
                    .with_appid(self.appid.clone());
            }
        }
    }

    /// Opens the page asked for, once the lxapp is in front.
    pub(crate) fn open_asked(&self, url: Option<String>, number: u64) {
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
            if let Err(error) = app.go_when_open(&url, false, number).await {
                crate::error!("{url} did not open: {error}").with_appid(app.appid.clone());
            }
        }));
    }

    /// Opens `url` as a page asked for, once the lxapp is in front. `reuse` goes back to the page
    /// also when its params are others, and gives it these.
    pub(crate) async fn go_when_open(
        &self,
        url: &str,
        reuse: bool,
        number: u64,
    ) -> Result<(), lingxia_error::Error> {
        if !self.takes_pages().await {
            self.warn_closed_first(url);
            return Ok(());
        }
        // A newer request for the same URL must not join one that will stand down.
        let key = format!("asked:{number}:{reuse}:{url}");
        let Some(mut ticket) = self.nav_queue.admit_in_time(&key).await else {
            return Ok(());
        };
        ticket.turn().await;
        // The tasks can reach the queue in reverse order, turning an old open into a Back.
        if number < self.launch_gate.last_page() {
            return Ok(());
        }
        let _ = self.cancel_active_plugin_flow_for_host_nav()?;
        if reuse && self.reuse_page(url)? {
            return Ok(());
        }
        match self.go_to_asked(url) {
            // It closed while its page was being made.
            Err(error)
                if error.is(lingxia_error::code::ABORT)
                    && matches!(
                        self.status(),
                        LxAppSessionStatus::Closing | LxAppSessionStatus::Closed
                    ) =>
            {
                self.warn_closed_first(url);
                Ok(())
            }
            done => done,
        }
    }

    fn warn_closed_first(&self, url: &str) {
        let path = url.split('?').next().unwrap_or_default();
        crate::warn!("{path} did not open: the lxapp closed first").with_appid(self.appid.clone());
    }

    /// Waits until a page may open over the first one; `false` when the lxapp closed instead. A
    /// host that is told what to present inside an open would present over the page.
    pub(crate) async fn takes_pages(&self) -> bool {
        let mut moved = self.opening_moved.subscribe();
        let opens = async {
            loop {
                moved.borrow_and_update();
                let presenting = matches!(
                    self.presentation_open_lock.try_lock(),
                    Err(std::sync::TryLockError::WouldBlock)
                );
                match self.status() {
                    LxAppSessionStatus::Opened if !presenting && self.open_told() => return true,
                    LxAppSessionStatus::Closing | LxAppSessionStatus::Closed if !presenting => {
                        return false;
                    }
                    _ => {}
                }
                if moved.changed().await.is_err() {
                    return false;
                }
            }
        };
        self.session.while_alive(opens).await.unwrap_or(false)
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
            Some(depth) => self.return_to(&pages[pages.len() - 1 - depth], depth, params)?,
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
