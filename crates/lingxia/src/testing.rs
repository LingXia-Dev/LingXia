//! Route tests on plain `cargo test`: no platform, no WebView.
//!
//! ```ignore
//! let host = lingxia::test_host!();
//! let note: Note = host.call("notes.add", json!({ "title": "a" })).await?;
//! ```

use crate::host::{
    self, ChannelContext, HostOutput, HostStream, HostStreamItem, JsonValue, LogicChannelInbound,
    LogicChannelOutbound,
};
use crate::provider::LxAppPermissions;
use crate::{AppSessionClass, HostAddon, LxApp};
use lxapp::PageInstance;
use lxapp::host::testing::TestSession;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::any::Any;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use tokio::sync::{mpsc, oneshot};

/// A [`TestHost`] with the calling crate's routes installed: `lingxia::test_host!()` in a
/// crate's own tests, `lingxia::test_host!(my_lib)` from an integration test or for a
/// library crate's routes.
// `crate::` is the caller's crate on purpose: its `host!` defines the routes.
#[allow(clippy::crate_in_macro_def)]
#[macro_export]
macro_rules! test_host {
    () => {
        $crate::testing::TestHost::__new(crate::__lingxia_install_routes)
    };
    ($krate:ident) => {
        $crate::testing::TestHost::__new(::$krate::__lingxia_install_routes)
    };
}

/// A [`TestStore`] whose apps reach the calling crate's routes, or `my_host`'s: a host crate's
/// routes include those of the native extensions it links.
#[cfg(feature = "standard")]
#[doc(hidden)]
#[allow(clippy::crate_in_macro_def)]
#[macro_export]
macro_rules! test_store {
    () => {
        $crate::testing::TestStore::__new(crate::__lingxia_install_routes)
    };
    ($krate:ident) => {
        $crate::testing::TestStore::__new(::$krate::__lingxia_install_routes)
    };
}

/// One lxapp session calling routes the way its pages do. Each one starts with fresh
/// `LxAppState<T>` values.
pub struct TestHost {
    session: TestSession,
    addons: Vec<Arc<dyn Any + Send + Sync>>,
    class: AppSessionClass,
    permissions: Option<LxAppPermissions>,
    /// Why the last call that failed did.
    failed: Mutex<Option<String>>,
}

impl TestHost {
    #[doc(hidden)]
    pub fn __new(install_routes: fn()) -> Self {
        install_routes();
        Self::session(AppSessionClass::StandardApp, Vec::new(), None)
    }

    fn session(
        class: AppSessionClass,
        addons: Vec<Arc<dyn Any + Send + Sync>>,
        permissions: Option<LxAppPermissions>,
    ) -> Self {
        let session =
            TestSession::new(class, permissions.clone()).expect("create the test lxapp session");
        for addon in &addons {
            session.provide(Arc::clone(addon));
        }
        Self {
            session,
            addons,
            class,
            permissions,
            failed: Mutex::default(),
        }
    }

    /// The addon a route's `lingxia::Host<A>` gets in this session.
    pub fn with_addon<A: HostAddon + 'static>(self, addon: A) -> Self {
        let addon: Arc<dyn Any + Send + Sync> = Arc::new(addon);
        self.session.provide(Arc::clone(&addon));
        let mut addons = self.addons.clone();
        addons.push(addon);
        Self { addons, ..self }
    }

    /// Calls routes as this session class, so audiences apply as they do for a real lxapp.
    /// A new session: earlier `LxAppState<T>` values are gone.
    pub fn as_class(self, class: AppSessionClass) -> Self {
        Self::session(class, self.addons, self.permissions)
    }

    /// Calls routes as an lxapp the app registry grants `permissions`, so a native extension's
    /// routes need its id among the privileges. A new session, as with [`Self::as_class`].
    pub fn with_permissions(self, permissions: LxAppPermissions) -> Self {
        Self::session(self.class, self.addons, Some(permissions))
    }

    /// The test lxapp, for a route that takes `Arc<LxApp>` directly.
    pub fn lxapp(&self) -> Arc<LxApp> {
        self.session.lxapp()
    }

    /// A GPU View page of the test lxapp, for a route that takes a [`PageVisit`](crate::PageVisit):
    /// calls through it arrive as calls through `page.native` do.
    pub fn page(&self) -> TestPage<'_> {
        TestPage {
            host: self,
            page: self.session.page(),
        }
    }

    /// The document a route shows with [`web_document::open`](crate::web_document::open), once it
    /// is open. Let the route run meanwhile, as with `tokio::join!`. Panics after ten seconds.
    #[cfg(feature = "webview")]
    pub async fn web_document(&self) -> TestWebDocument {
        let app = self.lxapp();
        let opened = async {
            loop {
                if let Some(document) = lxapp::web_document::TestDocument::in_window(&app) {
                    return TestWebDocument(document);
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(10), opened)
            .await
            .unwrap_or_else(|_| {
                let failed = self.failed.lock().unwrap().take();
                let why = failed.unwrap_or_else(|| "no `call` failed either".into());
                panic!("no route opened a web document: {why}")
            })
    }

    /// Calls a route and decodes its result. An unknown route, one this session's class may
    /// not call, and a route's own error all arrive as the error.
    pub async fn call<T: DeserializeOwned>(
        &self,
        route: &str,
        input: impl Serialize,
    ) -> crate::Result<T> {
        self.call_from(None, route, input).await
    }

    async fn call_from<T: DeserializeOwned>(
        &self,
        page: Option<&PageInstance>,
        route: &str,
        input: impl Serialize,
    ) -> crate::Result<T> {
        let answer = self.answer_from(page, route, input).await;
        if let Err(err) = &answer {
            *self.failed.lock().unwrap() = Some(format!("'{route}' failed with {err}"));
        }
        answer
    }

    async fn answer_from<T: DeserializeOwned>(
        &self,
        page: Option<&PageInstance>,
        route: &str,
        input: impl Serialize,
    ) -> crate::Result<T> {
        let payload = encode(&input)?;
        let invocation = self.session.invocation(page);
        let Some(handler) = host::lookup_host_for_caller(route, invocation.caller()) else {
            return match host::dispatch_host_call_sync(route, invocation, payload)? {
                HostOutput::Json(json) => decode(route, &json),
                HostOutput::Stream(_) => Err(crate::Error::internal(format!(
                    "native route '{route}' returned a stream"
                ))),
            };
        };
        let (_keep, cancel) = oneshot::channel();
        let output =
            host::__native::spawn(async move { handler.call(invocation, payload, cancel).await })
                .await
                .map_err(|err| {
                    crate::Error::internal(format!("native route '{route}' did not finish: {err}"))
                })??;
        match output {
            HostOutput::Json(json) => decode(route, &json),
            HostOutput::Stream(_) => Err(crate::Error::internal(format!(
                "native route '{route}' is a stream; call it with TestHost::stream"
            ))),
        }
    }

    /// Like [`call`](Self::call), with the route's own error enum (which also derives
    /// `Deserialize`) told apart from framework errors.
    pub async fn call_as<T: DeserializeOwned, E: DeserializeOwned>(
        &self,
        route: &str,
        input: impl Serialize,
    ) -> Result<T, RouteError<E>> {
        self.call(route, input)
            .await
            .map_err(RouteError::from_error)
    }

    /// Opens a channel route: [`TestChannel::send`] is what the page sends. Dropping the
    /// channel closes it, as leaving a page does.
    pub fn channel<S: Serialize, R: DeserializeOwned>(
        &self,
        route: &str,
        input: impl Serialize,
    ) -> crate::Result<TestChannel<S, R>> {
        self.channel_from(None, route, input)
    }

    fn channel_from<S: Serialize, R: DeserializeOwned>(
        &self,
        page: Option<&PageInstance>,
        route: &str,
        input: impl Serialize,
    ) -> crate::Result<TestChannel<S, R>> {
        let payload = encode(&input)?;
        let invocation = self.session.invocation(page);
        let handler =
            host::lookup_channel_for_caller(route, invocation.caller()).ok_or_else(|| {
                crate::Error::not_found(format!(
                    "native channel route '{route}' is not registered or not authorized"
                ))
            })?;
        let (ctx, inbound, outbound) =
            ChannelContext::<JsonValue, JsonValue>::for_logic(format!("test-{route}"));
        handler.on_open(invocation, ctx, payload);
        Ok(TestChannel {
            route: route.to_string(),
            inbound,
            outbound,
            closed: false,
            _types: PhantomData,
        })
    }

    /// Opens a stream route. Dropping the stream cancels it, as leaving a page does.
    pub fn stream<E: DeserializeOwned, R: DeserializeOwned>(
        &self,
        route: &str,
        input: impl Serialize,
    ) -> TestStream<E, R> {
        self.stream_from(None, route, input)
    }

    fn stream_from<E: DeserializeOwned, R: DeserializeOwned>(
        &self,
        page: Option<&PageInstance>,
        route: &str,
        input: impl Serialize,
    ) -> TestStream<E, R> {
        let route = route.to_string();
        let invocation = self.session.invocation(page);
        let (keep, cancel) = oneshot::channel();
        let state = match encode(&input) {
            Err(err) => State::Failed(Some(err)),
            Ok(payload) => {
                let handler = host::lookup_host_for_caller(&route, invocation.caller());
                let name = route.clone();
                State::Opening(Box::pin(async move {
                    let handler = handler.ok_or_else(|| {
                        crate::Error::not_found(format!(
                            "native stream route '{name}' is not registered or not authorized"
                        ))
                    })?;
                    match handler.call(invocation, payload, cancel).await? {
                        HostOutput::Stream(stream) => Ok(stream),
                        HostOutput::Json(_) => Err(crate::Error::internal(format!(
                            "native route '{name}' is not a stream; call it with TestHost::call"
                        ))),
                    }
                }))
            }
        };
        TestStream {
            route,
            state,
            result: None,
            _keep: keep,
            _types: PhantomData,
        }
    }
}

/// One visit of a page, from [`TestHost::page`]. Dropping it leaves the page, which ends every web
/// document it was granted.
///
/// ```ignore
/// let page = host.page();
/// let mut sign_in = page.stream::<SignInPage, Profile>("account.signIn", ());
/// let source = sign_in.next().await.unwrap()?.source;
/// page.web_document(&source).finish("my-app://signed-in?code=c&state=s");
/// let profile = sign_in.result().await?;
/// ```
pub struct TestPage<'a> {
    host: &'a TestHost,
    page: PageInstance,
}

impl TestPage<'_> {
    /// [`TestHost::call`] from this page.
    pub async fn call<T: DeserializeOwned>(
        &self,
        route: &str,
        input: impl Serialize,
    ) -> crate::Result<T> {
        self.host.call_from(Some(&self.page), route, input).await
    }

    /// [`TestHost::call_as`] from this page.
    pub async fn call_as<T: DeserializeOwned, E: DeserializeOwned>(
        &self,
        route: &str,
        input: impl Serialize,
    ) -> Result<T, RouteError<E>> {
        self.call(route, input)
            .await
            .map_err(RouteError::from_error)
    }

    /// [`TestHost::channel`] from this page.
    pub fn channel<S: Serialize, R: DeserializeOwned>(
        &self,
        route: &str,
        input: impl Serialize,
    ) -> crate::Result<TestChannel<S, R>> {
        self.host.channel_from(Some(&self.page), route, input)
    }

    /// [`TestHost::stream`] from this page.
    pub fn stream<E: DeserializeOwned, R: DeserializeOwned>(
        &self,
        route: &str,
        input: impl Serialize,
    ) -> TestStream<E, R> {
        self.host.stream_from(Some(&self.page), route, input)
    }

    /// The document a route granted this page as `source`, as if a `<webview>` showed it. Panics,
    /// with the reason, if this page may not show it: never granted here, or already over.
    #[cfg(feature = "webview")]
    #[track_caller]
    pub fn web_document(&self, source: &str) -> TestWebDocument {
        match lxapp::web_document::TestDocument::show(&self.page, source) {
            Ok(document) => TestWebDocument(document),
            Err(refused) => panic!("{refused}"),
        }
    }
}

impl Drop for TestPage<'_> {
    fn drop(&mut self) {
        self.page.leave_for_test();
    }
}

/// A web document on a page, from [`TestPage::web_document`], or in a window, from
/// [`TestHost::web_document`]: the test plays its outcome.
#[cfg(feature = "webview")]
pub struct TestWebDocument(lxapp::web_document::TestDocument);

#[cfg(feature = "webview")]
impl TestWebDocument {
    /// The site goes to `callback`, which [`WebDocument::wait`](crate::web_document::WebDocument::wait)
    /// returns. Panics if it is no address of the request's `callback_url`.
    #[track_caller]
    pub fn finish(self, callback: &str) {
        assert!(
            self.0.goes_to(callback),
            "this address is not one the request's `callback_url` ends at"
        );
    }

    /// The page takes its `<webview>` away, or the person closes the window.
    pub fn close(self) {
        self.0.close();
    }

    /// The process that renders it dies.
    pub fn crash(self) {
        self.0.crash();
    }
}

/// A route's error as [`TestHost::call_as`] reports it.
#[derive(Debug)]
pub enum RouteError<E> {
    /// The route's own error enum.
    Route(E),
    /// A framework error: an unknown or unauthorized route, bad input, `E_INTERNAL`.
    Framework(crate::Error),
}

impl<E: DeserializeOwned> RouteError<E> {
    /// The enum's `code` tag and `data` fields, as `#[derive(NativeError)]` sent them.
    fn from_error(error: crate::Error) -> Self {
        let mut fields = match error.data() {
            None => serde_json::Map::new(),
            Some(serde_json::Value::Object(fields)) => fields.clone(),
            Some(_) => return Self::Framework(error),
        };
        fields.insert("code".into(), error.code().into());
        match serde_json::from_value(serde_json::Value::Object(fields)) {
            Ok(route) => Self::Route(route),
            Err(_) => Self::Framework(error),
        }
    }
}

/// A channel route seen from the page.
pub struct TestChannel<S, R> {
    route: String,
    inbound: LogicChannelInbound,
    outbound: mpsc::UnboundedReceiver<LogicChannelOutbound>,
    closed: bool,
    _types: PhantomData<fn(S) -> R>,
}

impl<S: Serialize, R: DeserializeOwned> TestChannel<S, R> {
    /// Sends a message to the route.
    pub fn send(&self, message: S) -> crate::Result<()> {
        let json = serde_json::to_string(&message)
            .map_err(|err| crate::Error::invalid_arg(format!("channel message: {err}")))?;
        self.inbound.send_data(json);
        Ok(())
    }

    /// The route's next message; `None` once it closed the channel. A route that failed
    /// reports its error once, then `None`.
    pub async fn recv(&mut self) -> Option<crate::Result<R>> {
        if self.closed {
            return None;
        }
        match self.outbound.recv().await {
            Some(LogicChannelOutbound::Data(json)) => Some(decode(&self.route, &json)),
            Some(LogicChannelOutbound::Close { error }) => {
                self.closed = true;
                error.map(Err)
            }
            None => {
                self.closed = true;
                None
            }
        }
    }

    /// Closes the channel from the page; the route's `recv` sees the close.
    pub fn close(self) {}
}

impl<S, R> Drop for TestChannel<S, R> {
    fn drop(&mut self) {
        self.inbound.send_close(None);
    }
}

fn encode(input: &impl Serialize) -> crate::Result<Option<String>> {
    let value = serde_json::to_value(input)
        .map_err(|err| crate::Error::invalid_arg(format!("route input: {err}")))?;
    Ok((!value.is_null()).then(|| value.to_string()))
}

fn decode<T: DeserializeOwned>(route: &str, json: &str) -> crate::Result<T> {
    serde_json::from_str(json).map_err(|err| {
        crate::Error::internal(format!("native route '{route}' result: {err}: {json}"))
    })
}

type Opening = Pin<Box<dyn Future<Output = crate::Result<HostStream>> + Send>>;

enum State {
    Opening(Opening),
    Open(HostStream),
    Failed(Option<crate::Error>),
    Done,
}

/// A stream route's events, then its result.
pub struct TestStream<E, R> {
    route: String,
    state: State,
    result: Option<crate::Result<String>>,
    /// Held until the stream drops: dropping it cancels the route.
    _keep: oneshot::Sender<()>,
    _types: PhantomData<fn() -> (E, R)>,
}

impl<E: DeserializeOwned, R: DeserializeOwned> TestStream<E, R> {
    /// The next event; `None` once the route has returned or failed.
    pub async fn next(&mut self) -> Option<crate::Result<E>> {
        std::future::poll_fn(|cx| self.poll_event(cx)).await
    }

    /// Skips any remaining events and returns the route's result.
    pub async fn result(mut self) -> crate::Result<R> {
        while let Some(event) = self.next().await {
            event?;
        }
        match self.result.take() {
            Some(Ok(json)) => decode(&self.route, &json),
            Some(Err(err)) => Err(err),
            None => Err(crate::Error::internal(format!(
                "native stream route '{}' ended without a result",
                self.route
            ))),
        }
    }

    fn poll_event(&mut self, cx: &mut Context<'_>) -> Poll<Option<crate::Result<E>>> {
        loop {
            match &mut self.state {
                State::Opening(opening) => match opening.as_mut().poll(cx) {
                    Poll::Pending => return Poll::Pending,
                    Poll::Ready(Ok(stream)) => self.state = State::Open(stream),
                    Poll::Ready(Err(err)) => self.state = State::Failed(Some(err)),
                },
                State::Open(stream) => match stream.as_mut().poll_next(cx) {
                    Poll::Pending => return Poll::Pending,
                    Poll::Ready(Some(Ok(HostStreamItem::Event(json)))) => {
                        return Poll::Ready(Some(decode(&self.route, &json)));
                    }
                    Poll::Ready(Some(Ok(HostStreamItem::Return(json)))) => {
                        self.result = Some(Ok(json));
                        self.state = State::Done;
                    }
                    Poll::Ready(Some(Err(err))) => self.state = State::Failed(Some(err)),
                    Poll::Ready(None) => self.state = State::Done,
                },
                State::Failed(err) => {
                    if let Some(err) = err.take() {
                        self.result = Some(Err(err));
                    }
                    self.state = State::Done;
                }
                State::Done => return Poll::Ready(None),
            }
        }
    }
}

#[cfg(feature = "standard")]
mod store {
    use super::*;

    /// A host's installed lxapps, from [`test_store!`](crate::test_store): [`TestStore::install`]
    /// takes a package through the install path
    /// a downloaded update takes and opens it with its Logic running, so a test drives the app as
    /// the device would.
    #[doc(hidden)]
    pub struct TestStore(lxapp::host::testing::TestStore);

    impl TestStore {
        #[doc(hidden)]
        pub fn __new(install_routes: fn()) -> Self {
            Self::on(|phone| phone, install_routes)
        }

        /// As [`test_store!`](crate::test_store), with the apps on a desktop.
        #[doc(hidden)]
        pub fn __desktop(install_routes: fn()) -> Self {
            use lingxia_platform::traits::capabilities::HostCapabilities;
            let desktop = lingxia_platform::Platform::desktop().capabilities();
            Self::on(|phone| phone.with_capabilities(desktop), install_routes)
        }

        fn on(
            machine: impl FnOnce(lingxia_platform::Platform) -> lingxia_platform::Platform,
            install_routes: fn(),
        ) -> Self {
            static LOGIC: std::sync::Once = std::sync::Once::new();
            LOGIC.call_once(lingxia_logic::register_logic_runtime);
            install_routes();
            let store = Self(lxapp::host::testing::TestStore::new(machine).expect("test store"));
            // As at init: each registered addon gets its launcher once the runtime is up.
            crate::host_addon::run_install_logic_launchers();
            store
        }

        /// Makes `appid` the host's home app, which reaches its extensions without a registry
        /// grant. Once per process: a different home later panics.
        pub fn home(self, appid: &str) -> Self {
            let config = serde_json::json!({
                "productName": "Test",
                "productVersion": "1.0.0",
                "homeAppId": appid,
                "homeAppVersion": "1.0.0",
            });
            lingxia_host_config::AppConfig::parse_and_validate(&config.to_string())
                .and_then(lingxia_host_config::set_app_config)
                .expect("one home app per test process");
            self
        }

        /// Answers each app's privileges from `provider`, as the host's registry would. Once
        /// per process.
        pub fn registry(
            self,
            provider: impl crate::provider::LxAppRegistryProvider + 'static,
        ) -> Self {
            crate::provider::register_lxapp_registry_provider(Box::new(provider));
            self
        }

        /// Installs `package`, an lxapp build's output directory. A refused update keeps the
        /// installed version open, as on a device; a refused first install is the error.
        pub fn install(&self, package: impl AsRef<std::path::Path>) -> crate::Result<TestApp> {
            self.0.install(package.as_ref()).map(|app| TestApp { app })
        }

        /// Closes the app's session, as leaving it does.
        pub fn close(&self, app: TestApp) -> crate::Result<()> {
            self.0.close(&app.app.appid)
        }

        #[doc(hidden)]
        pub fn __close(&self, appid: &str) -> crate::Result<()> {
            self.0.close(appid)
        }

        /// Puts `package` where its app's next session starts from, without starting one.
        pub fn stage(&self, package: impl AsRef<std::path::Path>) -> crate::Result<String> {
            self.0.stage(package.as_ref())
        }

        /// Starts `package`'s app as a host control surface, as the native bootstrap does.
        pub fn control_surface(
            &self,
            package: impl AsRef<std::path::Path>,
        ) -> crate::Result<String> {
            Ok(self.0.control_surface(package.as_ref())?.appid.clone())
        }

        /// Opens `appid` as a sheet whose opener is already gone, so the open is refused.
        pub fn open_refused(&self, appid: &str) -> crate::Error {
            self.0.open_refused(appid)
        }

        /// Makes `appid` live with neither Logic nor a page, as a host has home as it starts.
        pub fn make_live(&self, appid: &str) -> crate::Result<()> {
            self.0.make_live(appid)
        }

        /// Starts `appid`'s Logic with no page, as the host starts home's at launch.
        pub fn start_logic(&self, appid: &str) -> crate::Result<()> {
            self.0.start_logic(appid).map(|_| ())
        }

        /// Whether `appid`'s current page counts as shown; `None` without a page.
        pub fn page_shown(&self, appid: &str) -> Option<bool> {
            self.0.page_shown(appid)
        }

        /// Finishes the load of `appid`'s current page, whose hooks its Logic hears from then on.
        pub async fn load_page(&self, appid: &str) -> crate::Result<()> {
            self.0.load_page(appid).await
        }

        /// Makes the views `appid`'s pages wait for, which lets its Logic navigate to them.
        pub async fn make_views(&self, appid: &str) -> crate::Result<()> {
            self.0.make_views(appid).await
        }

        /// Lays a page of `appid` over the whole window, as a host opens a plugin's cover.
        pub fn cover(&self, appid: &str, page: &str) -> crate::Result<String> {
            self.0.cover(appid, page)
        }

        /// Moves `appid` to opening, as an open does once it holds the presentation lock.
        pub fn begin_open(&self, appid: &str) -> bool {
            self.0.begin_open(appid)
        }

        /// Ends `appid` for a user open's worker if it may be; whether it did.
        #[cfg(feature = "standard")]
        pub fn preempt(&self, appid: &str) -> bool {
            self.0.preempt(appid)
        }

        /// When `appid`'s pending destroy fires, if one is pending.
        pub fn pending_destroy_deadline(&self, appid: &str) -> Option<std::time::Instant> {
            self.0.pending_destroy_deadline(appid)
        }

        /// The platform the store's apps run on; the recording fake in tests.
        pub fn platform(&self) -> std::sync::Arc<lingxia_platform::Platform> {
            self.0.platform()
        }

        /// `appid`'s next Logic context fails to start in its worker, as a failed init does.
        pub fn fail_next_logic_start(&self, appid: &str) {
            self.0.fail_next_logic_start(appid);
        }

        /// The delay of `appid`'s pending destroy, if one is pending.
        pub fn pending_destroy(&self, appid: &str) -> Option<std::time::Duration> {
            self.0.pending_destroy(appid)
        }
    }

    /// An installed lxapp, open with its Logic running.
    #[doc(hidden)]
    pub struct TestApp {
        app: Arc<LxApp>,
    }

    impl TestApp {
        pub fn version(&self) -> String {
            self.app.current_version()
        }

        /// Evaluates `script` in the app's Logic and awaits it; a throw keeps its code.
        pub async fn eval<T: DeserializeOwned>(&self, script: &str) -> crate::Result<T> {
            let value = self.app.eval_logic(script.to_string()).await.map_err(
                |(lxapp::EvalError::Thrown(err) | lxapp::EvalError::Unavailable(err))| err,
            )?;
            serde_json::from_value(value).map_err(|err| crate::Error::invalid_data(err.to_string()))
        }
    }
}
#[cfg(feature = "standard")]
#[doc(hidden)]
pub use store::{TestApp, TestStore};
