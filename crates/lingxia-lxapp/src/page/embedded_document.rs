//! Third-party documents a page shows inside itself.
//!
//! The page instance owns each one under a child tag and takes it down with
//! itself. The document is not trusted: it gets the embedded WebView profile
//! (no bridge), and every top-level load is judged here before it happens.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use http::{Response, StatusCode};
use lingxia_webview::runtime::destroy_webview_if_matches;
use lingxia_webview::{
    DocumentGeneration, IncomingWebMessage, LogLevel, NativeWebViewId, NavigationEvent,
    NavigationId, NavigationPolicy, NewWindowPolicy, SchemeOutcome, WebResourceResponse, WebTag,
    WebView, WebViewBuilder, WebViewController, WebViewDelegate, WebViewStateChange,
    canonical_origin,
};

use super::PageInstance;
use super::account::{
    Account, AuthorNotes, DocumentErrorHandler, DocumentLoadHandler, DocumentStateHandler,
    ListensHandler, RefusalLog,
};
use super::screen::Command;
use super::web_flow::{self, EmbeddedFlow, EmbeddedFlowDelegate, WebFlowEnd};
use crate::lxapp::LxApp;
use crate::web_navigation::loads_plain_http;

const MAX_SOURCE_BYTES: usize = 8192;
const ANDROID_LOCAL_DOMAIN_SUFFIX: &str = ".lx-local.invalid";

static NEXT_EMBED_FILE_HOST: AtomicU64 = AtomicU64::new(1);

fn next_embed_file_host() -> String {
    let id = NEXT_EMBED_FILE_HOST
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        .expect("embedded file host space exhausted");
    format!("embed-{id}")
}

fn is_reserved_local_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    lower == "lx-local.invalid" || lower.ends_with(ANDROID_LOCAL_DOMAIN_SUFFIX)
}

pub(super) fn is_internal_local_url(raw_url: &str) -> bool {
    if raw_url
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("lx://"))
    {
        return true;
    }
    let without_fragment = raw_url.split('#').next().unwrap_or(raw_url);
    let Ok(uri) = without_fragment.parse::<http::Uri>() else {
        return false;
    };
    uri.host().is_some_and(is_reserved_local_host)
}

/// Android `WebViewCompat` (`addDocumentStartJavaScript` / `addWebMessageListener`)
/// requires an HTTP/HTTPS standard scheme; custom schemes like `lx://` get an opaque
/// `"null"` origin in Chromium and never receive the mailbox. Serving packaged files
/// on a per-load `https://embed-<id>.lx-local.invalid/doc` origin intercepted locally
/// gives Android a real isolated standard origin while Apple and HarmonyOS use `lx://`.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalOriginScheme {
    Lx,
    HttpsInvalid,
}

impl LocalOriginScheme {
    const CURRENT: Self = if cfg!(target_os = "android") {
        Self::HttpsInvalid
    } else {
        Self::Lx
    };
}

/// Why a load did not happen in an embedded document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockedReason {
    /// A top-level load of a URL the page may not show.
    Navigation,
    /// A response that would have downloaded.
    Download,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BlockedLoad {
    pub url: String,
    pub reason: BlockedReason,
}

/// Why an embedded document failed; a `<webview>` reports it as an `LxError`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddedErrorCode {
    Source,
    NotGranted,
    Network,
    Crashed,
    /// It answered with a download, where a document was to be shown.
    Download,
    /// It leads to another app, where a document was to be shown.
    OpensApp,
    /// This device has no web view to show it in.
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddedSourceError {
    pub code: EmbeddedErrorCode,
    pub message: String,
}

impl From<EmbeddedSourceError> for lingxia_error::Error {
    fn from(source: EmbeddedSourceError) -> Self {
        match source.code {
            EmbeddedErrorCode::Source => {
                Self::invalid_arg(source.message).with_reason("sourceInvalid")
            }
            EmbeddedErrorCode::NotGranted => {
                Self::permission_denied(source.message).with_reason("sourceNotGranted")
            }
            EmbeddedErrorCode::Network => Self::network(source.message),
            EmbeddedErrorCode::Download => {
                Self::not_supported(source.message).with_reason("sourceIsDownload")
            }
            EmbeddedErrorCode::OpensApp => {
                Self::not_supported(source.message).with_reason("sourceOpensApp")
            }
            EmbeddedErrorCode::Crashed => {
                Self::invalid_state(source.message).with_reason("webviewCrashed")
            }
            EmbeddedErrorCode::Unsupported => {
                Self::not_supported(source.message).with_reason("webviewUnsupported")
            }
        }
    }
}

/// Message delivered from `window.lingxia.postMessage` after host origin verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbedDocumentMessage {
    /// Validated UTF-8 JSON (`<= 65536` bytes).
    pub json: String,
    /// `true` when `{ queue: true }` was requested.
    pub queued: bool,
    /// `"lxapp"` for packaged/`lx://` files, otherwise canonical `scheme://host[:port]`.
    pub origin: String,
}

/// Runs on a platform callback thread; keep it fast.
pub type BlockedLoadHandler = Arc<dyn Fn(BlockedLoad) + Send + Sync>;
pub type DocumentMessageHandler = Arc<dyn Fn(EmbedDocumentMessage) + Send + Sync>;
pub type DocumentFullscreenHandler = Arc<dyn Fn(bool) + Send + Sync>;

#[derive(Default)]
pub struct EmbeddedDocumentOptions {
    /// Narrows the lxapp's trusted domains to these hosts. It never widens
    /// them: a host must pass both.
    pub hosts: Option<Vec<String>>,
    /// Loaded in place of the source, which it was reached from: where the document was when its
    /// process ended.
    pub start_at: Option<String>,
    /// Every change of what the document shows, before the event that made it.
    pub on_state: Option<DocumentStateHandler>,
    /// Whether the page hears that a load failed. When it does not, the document before stays
    /// where the engine keeps it.
    pub listens: Option<ListensHandler>,
    pub on_blocked: Option<BlockedLoadHandler>,
    /// Address and title of a document that loaded, or went on in place.
    pub on_load: Option<DocumentLoadHandler>,
    pub on_message: Option<DocumentMessageHandler>,
    pub on_error: Option<DocumentErrorHandler>,
    pub on_fullscreen: Option<DocumentFullscreenHandler>,
}

#[derive(Debug, Clone)]
struct PinnedLocalFile {
    scheme: LocalOriginScheme,
    embed_host: String,
    file_path: PathBuf,
    mime_type: String,
    author_base: String,
}

impl PinnedLocalFile {
    fn origin(&self) -> String {
        match self.scheme {
            LocalOriginScheme::Lx => format!("lx://{}", self.embed_host),
            LocalOriginScheme::HttpsInvalid => {
                format!("https://{}{ANDROID_LOCAL_DOMAIN_SUFFIX}", self.embed_host)
            }
        }
    }

    fn internal_url(&self, query: Option<&str>, fragment: Option<&str>) -> String {
        let mut out = format!("{}/doc", self.origin());
        if let Some(q) = query {
            out.push('?');
            out.push_str(q);
        }
        if let Some(f) = fragment {
            out.push('#');
            out.push_str(f);
        }
        out
    }

    fn matches_uri(&self, uri: &http::Uri) -> bool {
        if uri.path() != "/doc" {
            return false;
        }
        match self.scheme {
            LocalOriginScheme::Lx => {
                uri.scheme_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case("lx"))
                    && uri
                        .host()
                        .is_some_and(|h| h.eq_ignore_ascii_case(&self.embed_host))
            }
            LocalOriginScheme::HttpsInvalid => {
                let expected_host = format!("{}{ANDROID_LOCAL_DOMAIN_SUFFIX}", self.embed_host);
                uri.scheme_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case("https"))
                    && uri.port_u16().is_none_or(|p| p == 443)
                    && uri
                        .host()
                        .is_some_and(|h| h.eq_ignore_ascii_case(&expected_host))
            }
        }
    }

    fn matches_url(&self, raw_url: &str) -> bool {
        let without_fragment = raw_url.split('#').next().unwrap_or(raw_url);
        let Ok(uri) = without_fragment.parse::<http::Uri>() else {
            return false;
        };
        self.matches_uri(&uri)
    }

    fn public_url(&self, loaded_url: &str) -> String {
        let fragment = loaded_url.split_once('#').map(|(_, f)| f);
        match fragment {
            Some(f) => format!("{}#{f}", self.author_base),
            None => self.author_base.clone(),
        }
    }
}

#[derive(Default)]
struct DocumentState {
    author_base: String,
    /// The packaged file of the source. It stays while the document is elsewhere: a step back may
    /// lead there.
    pinned_local: Option<PinnedLocalFile>,
}

impl DocumentState {
    fn public_url(&self, raw_url: &str) -> String {
        if let Some(local) = &self.pinned_local
            && local.matches_url(raw_url)
        {
            return local.public_url(raw_url);
        }
        raw_url.to_string()
    }
}

/// A live embedded document of one page.
#[derive(Clone)]
pub struct EmbeddedDocument {
    webtag: WebTag,
    webview: Arc<WebView>,
    content: DocumentContent,
}

#[derive(Clone)]
enum DocumentContent {
    /// What the page's own `src` names.
    Page(PageContent),
    /// A web flow cannot switch sources.
    Flow(Arc<EmbeddedFlow>),
}

#[derive(Clone)]
struct PageContent {
    policy: LoadPolicy,
    state: Arc<Mutex<DocumentState>>,
    account: Arc<Account>,
}

/// What became of [`EmbeddedDocument::reload`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reloaded {
    /// The document says itself how it goes on.
    Here,
    /// Its process is gone, and its view with it: open it again in another, there.
    InNewView { start_at: Option<String> },
}

impl EmbeddedDocument {
    pub fn webtag(&self) -> &WebTag {
        &self.webtag
    }

    pub fn webview(&self) -> &Arc<WebView> {
        &self.webview
    }

    pub fn exit_fullscreen(&self) -> Result<(), lingxia_error::Error> {
        self.webview.exit_fullscreen().map_err(Into::into)
    }

    fn account(&self) -> Option<Arc<Account>> {
        match &self.content {
            DocumentContent::Page(content) => Some(Arc::clone(&content.account)),
            DocumentContent::Flow(flow) => flow.account(),
        }
    }

    /// Navigate this document to a new `src`, performing an in-place
    /// `hashchange` without reloading when only `#fragment` changed.
    pub fn set_source(&self, src: &str) {
        let refused = match &self.content {
            DocumentContent::Page(content) if !web_flow::is_web_flow_source(src) => {
                match content.resolve(src) {
                    Ok(resolved) => return self.go_to(content, src, resolved),
                    Err(refused) => refused,
                }
            }
            _ => web_flow::not_granted(),
        };
        if let Some(account) = self.account() {
            account.unusable(src, refused);
        }
    }

    fn go_to(&self, content: &PageContent, src: &str, resolved: ResolvedEmbeddedSource) {
        let stays = content.account.screen().stays()
            && content
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .author_base
                == resolved.author_base();
        let sent = if stays {
            content.account.screen().renamed(src);
            let hash_value = match resolved.fragment() {
                Some(frag) => format!("#{frag}"),
                None => String::new(),
            };
            let encoded =
                serde_json::to_string(&hash_value).expect("serializing Rust string cannot fail");
            let script = format!("try {{ location.hash = {encoded}; }} catch (_) {{}}");
            self.webview.exec_js(&script)
        } else {
            let target_url = resolved.pin(&mut content.state());
            content.account.show(src, &target_url);
            self.webview.load_url(&target_url)
        };
        if let Err(error) = sent {
            content.account.not_sent(error);
        }
    }

    /// Loads what failed again, or the document shown.
    pub fn reload(&self) -> Reloaded {
        if let DocumentContent::Flow(flow) = &self.content {
            flow.reopens();
        }
        let command = self.account().and_then(|account| account.reload());
        if let Some(Command::Reopen(url)) = command {
            // A file of ours is the source itself; its address was this view's own.
            let start_at = (!is_internal_local_url(&url)).then_some(url);
            return Reloaded::InNewView { start_at };
        }
        self.carry_out(command);
        Reloaded::Here
    }

    /// One page back inside the document; nothing when it has none.
    pub fn go_back(&self) {
        self.carry_out(self.account().and_then(|account| account.go_back()));
    }

    fn carry_out(&self, command: Option<Command>) {
        let sent = match command {
            None | Some(Command::Reopen(_)) => return,
            Some(Command::Open(src)) => return self.set_source(&src),
            Some(Command::Load(url)) => self.webview.load_url(&url),
            Some(Command::Reload) => self.webview.reload(),
            Some(Command::GoBack) => self.webview.go_back(),
            Some(Command::Stop) => self.webview.stop_loading(),
        };
        if let Err(error) = sent
            && let Some(account) = self.account()
        {
            account.not_sent(error);
        }
    }

    fn destroy(&self) {
        if let DocumentContent::Flow(flow) = &self.content {
            flow.end(Err(WebFlowEnd::Closed));
        }
        destroy_webview_if_matches(&self.webtag, &self.webview);
    }
}

impl PageContent {
    fn state(&self) -> std::sync::MutexGuard<'_, DocumentState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn resolve(&self, src: &str) -> Result<ResolvedEmbeddedSource, EmbeddedSourceError> {
        let lxapp = self
            .policy
            .lxapp
            .upgrade()
            .ok_or_else(|| EmbeddedSourceError {
                code: EmbeddedErrorCode::Source,
                message: "owning lxapp is closed".to_string(),
            })?;
        resolve_embedded_source(
            src,
            self.policy.hosts.as_deref(),
            crate::is_dev_session(),
            |host| lxapp.is_domain_allowed(host),
            |path| lxapp.resolve_accessible_path(path),
        )
    }
}

impl ResolvedEmbeddedSource {
    /// Makes it the source of a document with this `state`, and answers the address to load.
    fn pin(self, state: &mut DocumentState) -> String {
        state.author_base = self.author_base().to_string();
        match self {
            Self::Network { url, .. } => {
                state.pinned_local = None;
                url
            }
            Self::LocalFile {
                author_base,
                file_path,
                query,
                fragment,
            } => {
                let reuse_host = state
                    .pinned_local
                    .as_ref()
                    .filter(|prev| prev.file_path == file_path)
                    .map(|prev| prev.embed_host.clone());
                let embed_host = reuse_host.unwrap_or_else(next_embed_file_host);
                let mime_type = LxApp::infer_mime_type(&file_path.to_string_lossy()).to_string();
                let pinned = PinnedLocalFile {
                    scheme: LocalOriginScheme::CURRENT,
                    embed_host,
                    file_path,
                    mime_type,
                    author_base,
                };
                let url = pinned.internal_url(query.as_deref(), fragment.as_deref());
                state.pinned_local = Some(pinned);
                url
            }
        }
    }
}

/// What the top level of an embedded document may load.
#[derive(Clone)]
struct LoadPolicy {
    hosts: Option<Vec<String>>,
    lxapp: std::sync::Weak<crate::LxApp>,
}

impl LoadPolicy {
    fn allows_network(&self, url: &str) -> bool {
        let Some(lxapp) = self.lxapp.upgrade() else {
            return false;
        };
        top_level_load_allowed(
            url,
            self.hosts.as_deref(),
            crate::is_dev_session(),
            |host| lxapp.is_domain_allowed(host),
        )
    }

    fn allows_top_level(&self, url: &str, state: &Mutex<DocumentState>, account: &Account) -> bool {
        if is_internal_local_url(url) {
            return account.screen().may_show_files()
                && state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pinned_local
                    .as_ref()
                    .is_some_and(|pinned| pinned.matches_url(url));
        }
        self.allows_network(url)
    }
}

fn not_trusted(host: &str) -> String {
    format!(
        "{host} is not granted to this lxapp: its hosts come from the app registry, or for a bundled lxapp from `resources.bundles[].permissions.network` in lingxia.yaml"
    )
}

pub(super) fn answered_with_download() -> EmbeddedSourceError {
    EmbeddedSourceError {
        code: EmbeddedErrorCode::Download,
        message: "the address answered with a download".to_string(),
    }
}

/// Why a load that was to be the first of its document was refused: what naming the address as the
/// source gives.
fn refusal(reason: BlockedReason, url: &str, dev_session: bool) -> EmbeddedSourceError {
    if reason == BlockedReason::Download {
        return answered_with_download();
    }
    let (scheme, _) = url.split_once(':').unwrap_or((url, ""));
    let web = |host: &str| {
        scheme.eq_ignore_ascii_case("https")
            || scheme.eq_ignore_ascii_case("http") && loads_plain_http(host, dev_session)
    };
    match lingxia_webview::url_host(url).filter(|host| web(host) && !is_reserved_local_host(host)) {
        Some(host) => EmbeddedSourceError {
            code: EmbeddedErrorCode::NotGranted,
            message: not_trusted(&host),
        },
        None => EmbeddedSourceError {
            code: EmbeddedErrorCode::Source,
            message: format!("a <webview> does not show a {scheme}: address"),
        },
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ResolvedEmbeddedSource {
    Network {
        url: String,
        author_base: String,
        fragment: Option<String>,
    },
    LocalFile {
        author_base: String,
        file_path: PathBuf,
        query: Option<String>,
        fragment: Option<String>,
    },
}

impl ResolvedEmbeddedSource {
    fn author_base(&self) -> &str {
        match self {
            Self::Network { author_base, .. } | Self::LocalFile { author_base, .. } => author_base,
        }
    }

    fn fragment(&self) -> Option<&str> {
        match self {
            Self::Network { fragment, .. } | Self::LocalFile { fragment, .. } => {
                fragment.as_deref()
            }
        }
    }
}

/// Resolve an author `<webview src>` into either an allowed network URL or an
/// accessible packaged / `lx://` file, telling a refused source from a host
/// outside the granted domains.
fn resolve_embedded_source(
    raw_src: &str,
    hosts: Option<&[String]>,
    dev_session: bool,
    domain_allowed: impl Fn(&str) -> bool,
    resolve_file: impl Fn(&str) -> Result<PathBuf, lingxia_error::Error>,
) -> Result<ResolvedEmbeddedSource, EmbeddedSourceError> {
    let src = raw_src.trim();
    if src.is_empty() || src.len() > MAX_SOURCE_BYTES || src.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return Err(EmbeddedSourceError {
            code: EmbeddedErrorCode::Source,
            message: "invalid <webview src>".to_string(),
        });
    }

    let (without_fragment, fragment) = match src.split_once('#') {
        Some((base, frag)) => (base, Some(frag.to_string())),
        None => (src, None),
    };

    let lower = without_fragment.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        let secure = lower.starts_with("https://");
        let uri: http::Uri = without_fragment.parse().map_err(|_| EmbeddedSourceError {
            code: EmbeddedErrorCode::Source,
            message: format!("invalid URL in <webview src>: {raw_src}"),
        })?;
        let Some(host) = uri.host().filter(|host| !host.is_empty()) else {
            return Err(EmbeddedSourceError {
                code: EmbeddedErrorCode::Source,
                message: format!("missing host in <webview src>: {raw_src}"),
            });
        };
        if !secure && !loads_plain_http(host, dev_session) {
            return Err(EmbeddedSourceError {
                code: EmbeddedErrorCode::Source,
                message: "<webview src> requires https, a packaged file, or an lx:// file"
                    .to_string(),
            });
        }
        if is_reserved_local_host(host) {
            return Err(EmbeddedSourceError {
                code: EmbeddedErrorCode::Source,
                message: format!("reserved internal host in <webview src>: {host}"),
            });
        }
        if let Some(hosts) = hosts
            && !hosts
                .iter()
                .any(|allowed| allowed.eq_ignore_ascii_case(host))
        {
            return Err(EmbeddedSourceError {
                code: EmbeddedErrorCode::NotGranted,
                message: not_trusted(host),
            });
        }
        if !domain_allowed(host) {
            return Err(EmbeddedSourceError {
                code: EmbeddedErrorCode::NotGranted,
                message: not_trusted(host),
            });
        }
        return Ok(ResolvedEmbeddedSource::Network {
            url: src.to_string(),
            author_base: without_fragment.to_string(),
            fragment,
        });
    }

    let (bare_path, query) = match without_fragment.split_once('?') {
        Some((path, q)) => (path, Some(q.to_string())),
        None => (without_fragment, None),
    };
    if !bare_path.starts_with("lx://") && (bare_path.starts_with('/') || bare_path.contains(':')) {
        return Err(EmbeddedSourceError {
            code: EmbeddedErrorCode::Source,
            message: format!(
                "<webview src> must be an https URL, a packaged path, or an lx:// file: {raw_src}"
            ),
        });
    }
    let file_path = resolve_file(bare_path).map_err(|err| EmbeddedSourceError {
        code: EmbeddedErrorCode::Source,
        message: err.to_string(),
    })?;
    if !file_path.is_file() {
        return Err(EmbeddedSourceError {
            code: EmbeddedErrorCode::Source,
            message: format!("packaged or lx:// file not found: {bare_path}"),
        });
    }
    Ok(ResolvedEmbeddedSource::LocalFile {
        author_base: without_fragment.to_string(),
        file_path,
        query,
        fragment,
    })
}

/// `https` to a host the lxapp trusts. A dev session also admits `http` where the system does, so
/// a suite can use a fixture server; which hosts it reaches is still the
/// domain check's decision. Everything else (`tel:`, `about:`, custom
/// schemes, a URL with no host) is refused.
fn top_level_load_allowed(
    url: &str,
    hosts: Option<&[String]>,
    dev_session: bool,
    domain_allowed: impl Fn(&str) -> bool,
) -> bool {
    let without_fragment = url.split('#').next().unwrap_or(url);
    let Ok(uri) = without_fragment.parse::<http::Uri>() else {
        return false;
    };
    let secure = match uri.scheme_str() {
        Some(scheme) if scheme.eq_ignore_ascii_case("https") => true,
        Some(scheme) if scheme.eq_ignore_ascii_case("http") => false,
        _ => return false,
    };
    let Some(host) = uri.host().filter(|host| !host.is_empty()) else {
        return false;
    };
    if !secure && !loads_plain_http(host, dev_session) {
        return false;
    }
    if is_reserved_local_host(host) {
        return false;
    }
    if let Some(hosts) = hosts
        && !hosts
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(host))
    {
        return false;
    }
    domain_allowed(host)
}

/// Whether the web content `app` embeds may take the microphone. A guest needs what lets it
/// record; home needs nothing more than the system's permission.
fn may_hear(app: &crate::LxApp) -> bool {
    let granted = crate::LxAppSecurityPrivilege::new("microphone")
        .is_ok_and(|microphone| app.is_granted_security_privilege(&microphone));
    granted || lingxia_host_config::capability::audio_record(&app.appid, false)
}

/// Verify whether a web permission request (`origin`, `is_main_frame`) belongs
/// to the currently committed, authorized top-level document.
fn permission_origin_allowed(
    raw_origin: &str,
    is_main_frame: Option<bool>,
    current_top_origin: Option<&str>,
    policy_allows_network: impl Fn(&str) -> bool,
) -> bool {
    if is_main_frame == Some(false) {
        return false;
    }
    let Some(origin) = canonical_origin(raw_origin) else {
        return false;
    };
    let Some(top_origin) = current_top_origin else {
        return false;
    };
    if !origin.eq_ignore_ascii_case(top_origin) {
        return false;
    }
    if is_internal_local_url(&origin) {
        return true;
    }
    policy_allows_network(&origin)
}

struct EmbeddedWebViewDelegate(Arc<Account>);

impl WebViewDelegate for EmbeddedWebViewDelegate {
    fn on_navigation_event(&self, event: NavigationEvent) {
        self.0.on_navigation_event(event);
    }

    fn on_document_committed(
        &self,
        _native_view: NativeWebViewId,
        _generation: DocumentGeneration,
        navigation_id: NavigationId,
    ) {
        self.0.on_document_committed(navigation_id);
    }

    fn on_loading_ended(&self, _native_view: NativeWebViewId) {
        self.0.on_loading_ended();
    }

    fn on_webview_state_change(&self, change: WebViewStateChange) {
        self.0.on_state_change(change);
    }

    fn on_web_content_process_terminated(&self, _native_view: NativeWebViewId) {
        self.0.crashed("the web page's process ended");
    }

    fn handle_post_message(&self, _message: IncomingWebMessage) {
        // EmbeddedDocument installs no lxapp bridge transport.
    }

    fn log(&self, _level: LogLevel, _message: &str) {
        // Third-party document console never enters lxapp logs.
    }
}

fn serve_pinned_local_file(
    req: http::Request<Vec<u8>>,
    state: &Mutex<DocumentState>,
    account: &Account,
) -> SchemeOutcome {
    if !account.screen().may_show_files() {
        return not_found_scheme_response();
    }
    let pinned = state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .pinned_local
        .clone();
    let Some(pinned) = pinned else {
        return not_found_scheme_response();
    };
    if !pinned.matches_uri(req.uri()) {
        return not_found_scheme_response();
    }
    let Ok(meta) = std::fs::metadata(&pinned.file_path) else {
        return not_found_scheme_response();
    };
    let response = Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", pinned.mime_type.as_str())
        .header("Content-Length", meta.len().to_string())
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", "null")
        .body(())
        .expect("static response headers are valid");
    let (parts, _) = response.into_parts();
    let res: WebResourceResponse = (parts, pinned.file_path).into();
    SchemeOutcome::Handled(res)
}

fn not_found_scheme_response() -> SchemeOutcome {
    let response = Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header("Content-Type", "text/plain; charset=utf-8")
        .body(())
        .expect("static 404 headers are valid");
    let (parts, _) = response.into_parts();
    let res: WebResourceResponse = (parts, b"Not Found".to_vec()).into();
    SchemeOutcome::Handled(res)
}

impl PageInstance {
    /// Validate an author `<webview src>` synchronously without creating a WebView.
    pub fn check_embedded_source(
        &self,
        src: &str,
        hosts: Option<&[String]>,
    ) -> Result<(), EmbeddedSourceError> {
        let lxapp = self.owning_lxapp();
        resolve_embedded_source(
            src,
            hosts,
            crate::is_dev_session(),
            |host| lxapp.is_domain_allowed(host),
            |path| lxapp.resolve_accessible_path(path),
        )
        .map(|_| ())
    }

    /// Create the embedded document `node_id` of this page and load `url`.
    ///
    /// Fails when `url` is not one the page may show, when the node already
    /// has a document, or when the WebView cannot be created.
    pub async fn open_embedded_document(
        &self,
        node_id: &str,
        url: &str,
        options: EmbeddedDocumentOptions,
    ) -> Result<EmbeddedDocument, lingxia_error::Error> {
        self.open_embedded_document_typed(node_id, url, options)
            .await
            .map_err(|err| match err {
                OpenEmbeddedError::Source(source) => source.into(),
                OpenEmbeddedError::Runtime(error) => error,
                OpenEmbeddedError::Closed => WebFlowEnd::Unavailable.into(),
            })
    }

    /// Typed variant telling a refused or ungranted source from WebView
    /// creation / network errors.
    pub async fn open_embedded_document_typed(
        &self,
        node_id: &str,
        url: &str,
        options: EmbeddedDocumentOptions,
    ) -> Result<EmbeddedDocument, OpenEmbeddedError> {
        let opened = self.open_document(node_id, url, options).await;
        if let Err(OpenEmbeddedError::Source(refused)) = &opened
            && let Some(log) = self.refusal_log()
        {
            log(refused);
        }
        opened
    }

    async fn open_document(
        &self,
        node_id: &str,
        url: &str,
        mut options: EmbeddedDocumentOptions,
    ) -> Result<EmbeddedDocument, OpenEmbeddedError> {
        let webtag = self.webtag().child(node_id).ok_or_else(|| {
            OpenEmbeddedError::Runtime(lingxia_error::Error::invalid_arg(format!(
                "invalid embedded document id: {node_id:?}"
            )))
        })?;
        if self.embedded_document(node_id).is_some() {
            return Err(OpenEmbeddedError::Runtime(
                lingxia_error::Error::invalid_arg(format!(
                    "embedded document {node_id:?} is already open"
                )),
            ));
        }
        if web_flow::is_web_flow_source(url) {
            return self.open_web_flow(node_id, webtag, url, options).await;
        }
        let lxapp = self.owning_lxapp();
        let resolved = resolve_embedded_source(
            url,
            options.hosts.as_deref(),
            crate::is_dev_session(),
            |host| lxapp.is_domain_allowed(host),
            |path| lxapp.resolve_accessible_path(path),
        )
        .map_err(OpenEmbeddedError::Source)?;

        let policy = LoadPolicy {
            hosts: options.hosts.take(),
            lxapp: Arc::downgrade(&lxapp),
        };
        let mut state = DocumentState::default();
        let source_url = resolved.pin(&mut state);
        let state = Arc::new(Mutex::new(state));
        let public_state = Arc::clone(&state);
        let account = Account::new(
            url,
            &source_url,
            Some(Box::new(move |url| {
                public_state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .public_url(url)
            })),
            &mut options,
            AuthorNotes {
                unheard: self.empty_box_warning(url),
                refused: self.refusal_log(),
            },
        );
        let start_url = options
            .start_at
            .take()
            .filter(|url| policy.allows_network(url))
            .unwrap_or(source_url);
        let blocked: BlockedLoadHandler = options.on_blocked.unwrap_or_else(|| Arc::new(|_| {}));
        let report = |reason: BlockedReason| {
            let blocked = blocked.clone();
            let account = Arc::clone(&account);
            move |url: &str| {
                blocked(BlockedLoad {
                    url: url.to_string(),
                    reason,
                });
                account.refused(url, refusal(reason, url, crate::is_dev_session()));
            }
        };

        let navigation_policy = policy.clone();
        let navigation_state = Arc::clone(&state);
        let navigation_account = Arc::clone(&account);
        let navigation_blocked = report(BlockedReason::Navigation);

        let window_policy = policy.clone();
        let window_state = Arc::clone(&state);
        let window_account = Arc::clone(&account);
        let window_blocked = blocked.clone();

        let scheme_state = Arc::clone(&state);
        let scheme_account = Arc::clone(&account);
        let message_policy = policy.clone();
        let message_state = Arc::clone(&state);
        let on_message = options.on_message;

        let perm_policy = policy.clone();
        let perm_account = Arc::clone(&account);
        let perm_appid = lxapp.appid.clone();
        let perm_app = Arc::downgrade(&lxapp);

        let mut builder = WebViewBuilder::embedded(webtag.clone())
            .delegate(Arc::new(EmbeddedWebViewDelegate(Arc::clone(&account))))
            .on_scheme("lx", move |req| {
                let state = Arc::clone(&scheme_state);
                let account = Arc::clone(&scheme_account);
                async move { serve_pinned_local_file(req, &state, &account) }
            })
            // Subframes and subresources are the document's own business; the
            // page only decides which document it shows.
            .on_navigation(move |request| {
                if !request.is_main_frame {
                    return NavigationPolicy::Allow;
                }
                if navigation_policy.allows_top_level(
                    &request.url,
                    &navigation_state,
                    &navigation_account,
                ) {
                    navigation_account.allowed(&request.url, request.sends_form);
                    NavigationPolicy::Allow
                } else {
                    navigation_blocked(&request.url);
                    NavigationPolicy::Cancel
                }
            })
            // Judged here, not left to the navigation handler: a load the
            // host starts itself does not reach that handler on Android.
            .on_new_window(move |target_url| {
                if window_policy.allows_top_level(target_url, &window_state, &window_account) {
                    window_account.allowed(target_url, false);
                    NewWindowPolicy::LoadInSelf
                } else {
                    // Not a load of this document: nothing of it ends here.
                    window_blocked(BlockedLoad {
                        url: target_url.to_string(),
                        reason: BlockedReason::Navigation,
                    });
                    NewWindowPolicy::Cancel
                }
            })
            .on_download_blocked(report(BlockedReason::Download))
            .on_permission_origin(move |origin, is_main_frame, microphone| {
                if microphone && !perm_app.upgrade().is_some_and(|app| may_hear(&app)) {
                    crate::warn!(
                        "a <webview> was refused the microphone: its lxapp has no `microphone` grant"
                    )
                    .with_appid(perm_appid.clone());
                    return false;
                }
                // A document may ask before it is drawn.
                let top_origins: Vec<String> = perm_account
                    .screen()
                    .top_level_urls()
                    .filter_map(canonical_origin)
                    .collect();
                top_origins.iter().any(|top_origin| {
                    permission_origin_allowed(
                        origin,
                        is_main_frame,
                        Some(top_origin),
                        |net_origin| perm_policy.allows_network(net_origin),
                    )
                })
            });

        #[cfg(target_os = "android")]
        {
            let https_scheme_state = Arc::clone(&state);
            let https_scheme_account = Arc::clone(&account);
            builder = builder.on_scheme("https", move |req| {
                let state = Arc::clone(&https_scheme_state);
                let account = Arc::clone(&https_scheme_account);
                async move {
                    if req.uri().host().is_some_and(is_reserved_local_host) {
                        serve_pinned_local_file(req, &state, &account)
                    } else {
                        SchemeOutcome::PassThrough
                    }
                }
            });
        }

        if let Some(on_message) = on_message {
            builder = builder.on_embed_message(move |msg| {
                let is_local = is_internal_local_url(&msg.origin);
                let allowed = if is_local {
                    message_state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .pinned_local
                        .as_ref()
                        .is_some_and(|pinned| msg.origin.eq_ignore_ascii_case(&pinned.origin()))
                } else {
                    message_policy.allows_network(&msg.origin)
                };
                if !allowed {
                    return;
                }
                let origin = if is_local {
                    "lxapp".to_string()
                } else {
                    msg.origin
                };
                on_message(EmbedDocumentMessage {
                    json: msg.json,
                    queued: msg.queued,
                    origin,
                });
            });
        }

        if let Some(on_fullscreen) = options.on_fullscreen {
            builder = builder.on_fullscreen(move |fullscreen| on_fullscreen(fullscreen));
        }

        let session = builder.create();
        let webview = session
            .wait_ready()
            .await
            .map_err(|e| OpenEmbeddedError::Runtime(e.into()))?;
        account.attach(&webview);
        let document = EmbeddedDocument {
            webtag,
            webview,
            content: DocumentContent::Page(PageContent {
                policy,
                state,
                account,
            }),
        };
        self.attach_embedded_document(node_id, &document)?;
        self.load_embedded_document(node_id, &document, start_url)
            .await?;
        Ok(document)
    }

    /// Tells the author, in a dev session, that the box of `src` is empty and its page has no way
    /// to notice.
    pub fn empty_box_warning(&self, src: &str) -> Option<Box<dyn FnOnce() + Send>> {
        if !crate::is_dev_session() {
            return None;
        }
        let (page, appid) = self.name_for_author();
        let source = if web_flow::is_web_flow_source(src) {
            "a web flow native code owns".to_string()
        } else {
            format!("<webview src=\"{src}\">")
        };
        Some(Box::new(move || {
            crate::warn!(
                "page `{page}` shows an empty box: {source} failed and nothing hears it. Give the \
                 <webview> `onError`, or a `webView` handle and show its `status`"
            )
            .with_appid(appid);
        }))
    }

    /// Logs, in a dev session, a source this page was not granted: once, and heard or not, since
    /// the person reads nothing of it.
    fn refusal_log(&self) -> Option<RefusalLog> {
        static LOGGED: LazyLock<Mutex<HashSet<(String, String, String)>>> =
            LazyLock::new(Default::default);
        if !crate::is_dev_session() {
            return None;
        }
        let (page, appid) = self.name_for_author();
        Some(Box::new(move |refused| {
            let message = &refused.message;
            let news = refused.code == EmbeddedErrorCode::NotGranted
                && LOGGED
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert((appid.clone(), page.clone(), message.clone()));
            if news {
                crate::warn!("page `{page}`: a <webview> was refused its source: {message}")
                    .with_appid(appid.clone());
            }
        }))
    }

    /// This page as its author names it, and its app.
    fn name_for_author(&self) -> (String, String) {
        let app = self.owning_lxapp();
        let path = self.path();
        let page = app.config().page_name_by_path(&path).unwrap_or(path);
        (page, app.appid.clone())
    }

    /// Mount the web flow claimed by this node.
    async fn open_web_flow(
        &self,
        node_id: &str,
        webtag: WebTag,
        source: &str,
        mut options: EmbeddedDocumentOptions,
    ) -> Result<EmbeddedDocument, OpenEmbeddedError> {
        let flow = self
            .claimed_web_flow(source, node_id)
            .map_err(OpenEmbeddedError::Source)?;
        let account = Account::new(
            source,
            &flow.start_url().unwrap_or_default(),
            None,
            &mut options,
            AuthorNotes {
                unheard: self.empty_box_warning(source),
                refused: None,
            },
        );
        flow.tell(&account);
        let navigation = Arc::clone(&flow);
        let new_window = Arc::clone(&flow);
        let download = Arc::clone(&flow);
        let session = WebViewBuilder::web_flow(webtag.clone())
            .delegate(Arc::new(EmbeddedFlowDelegate {
                flow: Arc::clone(&flow),
                account: Arc::clone(&account),
            }))
            .on_navigation(move |request| navigation.on_navigation(request))
            .on_new_window(move |url| new_window.on_new_window(url))
            .on_download_blocked(move |url| download.on_download_blocked(url))
            .create();
        let given_up = |error: &dyn std::fmt::Display| {
            flow.end(Err(WebFlowEnd::Unavailable));
            crate::warn!("a web flow native code owns could not be shown: {error}");
            OpenEmbeddedError::Closed
        };
        let webview = session
            .wait_ready()
            .await
            .map_err(|error| given_up(&error))?;
        account.attach(&webview);
        let live = flow.attach(&webview);
        let document = EmbeddedDocument {
            webtag,
            webview,
            content: DocumentContent::Flow(Arc::clone(&flow)),
        };
        self.attach_embedded_document(node_id, &document)
            .map_err(|_| given_up(&"its page has ended"))?;
        // Ended already: it stays blank until the page removes it.
        if live && let Some(start_url) = flow.start_url() {
            self.load_embedded_document(node_id, &document, start_url)
                .await
                // The engine's own words may hold the address.
                .map_err(|_| given_up(&"its first load did not begin"))?;
        }
        Ok(document)
    }

    fn attach_embedded_document(
        &self,
        node_id: &str,
        document: &EmbeddedDocument,
    ) -> Result<(), OpenEmbeddedError> {
        let raced = {
            let mut documents = self.embedded_documents();
            if documents.contains_key(node_id) || self.is_discarded() {
                true
            } else {
                documents.insert(node_id.to_string(), document.clone());
                false
            }
        };
        if raced {
            document.destroy();
            return Err(OpenEmbeddedError::Runtime(
                lingxia_error::Error::invalid_arg(format!(
                    "embedded document {node_id:?} could not be attached to its page"
                )),
            ));
        }

        Ok(())
    }

    async fn load_embedded_document(
        &self,
        node_id: &str,
        document: &EmbeddedDocument,
        url: String,
    ) -> Result<(), OpenEmbeddedError> {
        let load_wv = document.webview.clone();
        let loaded = rong_rt::RongExecutor::global()
            .spawn_blocking(move || load_wv.load_url(&url))
            .await
            .map_err(|err| {
                OpenEmbeddedError::Runtime(lingxia_error::Error::internal(format!(
                    "embedded load task failed: {err}"
                )))
            })?;
        if let Err(error) = loaded {
            let page = self.clone();
            let id = node_id.to_owned();
            std::mem::drop(rong_rt::RongExecutor::global().spawn_blocking(move || {
                page.close_embedded_document(&id);
            }));
            return Err(OpenEmbeddedError::Runtime(error.into()));
        }
        Ok(())
    }

    /// The live embedded document `node_id` of this page.
    pub fn embedded_document(&self, node_id: &str) -> Option<EmbeddedDocument> {
        self.embedded_documents().get(node_id).cloned()
    }

    /// Destroy the embedded document `node_id`. `false` when there is none.
    pub fn close_embedded_document(&self, node_id: &str) -> bool {
        let document = self.embedded_documents().remove(node_id);
        document.inspect(EmbeddedDocument::destroy).is_some()
    }

    /// Destroy every embedded document belonging to this page.
    pub fn close_all_embedded_documents(&self) {
        destroy_all(&self.inner.embedded_documents);
    }

    fn embedded_documents(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, EmbeddedDocument>> {
        self.inner
            .embedded_documents
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[derive(Debug)]
pub enum OpenEmbeddedError {
    Source(EmbeddedSourceError),
    Runtime(lingxia_error::Error),
    /// What native code owns could not be shown and is over: the page has heard so already.
    Closed,
}

/// Take down every embedded document of a page that is going away.
pub(super) fn destroy_all(
    documents: &std::sync::Mutex<std::collections::HashMap<String, EmbeddedDocument>>,
) {
    let documents: Vec<EmbeddedDocument> = documents
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .drain()
        .map(|(_, document)| document)
        .collect();
    for document in documents {
        document.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EmbeddedErrorCode, LocalOriginScheme, PinnedLocalFile, ResolvedEmbeddedSource, may_hear,
        permission_origin_allowed, resolve_embedded_source, top_level_load_allowed,
    };
    use std::path::PathBuf;

    fn allowed(url: &str, hosts: Option<&[&str]>, dev_session: bool) -> bool {
        let hosts: Option<Vec<String>> =
            hosts.map(|hosts| hosts.iter().map(|host| host.to_string()).collect());
        top_level_load_allowed(url, hosts.as_deref(), dev_session, |host| {
            host != "untrusted.example"
        })
    }

    #[test]
    fn only_https_to_a_trusted_host_loads() {
        assert!(allowed("https://maps.example/a?b=1#c", None, false));
        assert!(allowed("HTTPS://Maps.Example/", None, false));
        assert!(!allowed("https://untrusted.example/", None, false));
        assert!(!allowed("http://maps.example/", None, false));
        for url in [
            "tel:10086",
            "mailto:a@maps.example",
            "about:blank",
            "intent://maps.example/#Intent;end",
            "lx://app/index.html",
            "javascript:alert(1)",
            "data:text/html,hi",
            "https:///no-host",
            "",
        ] {
            assert!(!allowed(url, None, true), "{url}");
        }
    }

    #[test]
    fn a_dev_session_admits_http_and_nothing_else() {
        assert!(allowed("http://127.0.0.1:18473/page", None, true));
        assert!(!allowed("http://untrusted.example/", None, true));
        assert_eq!(
            allowed("http://maps.example/", None, true),
            !cfg!(target_vendor = "apple"),
            "WebKit would wait for it without a word"
        );
        assert!(!allowed("ftp://maps.example/", None, true));
    }

    #[test]
    fn the_host_list_narrows_and_never_widens() {
        let hosts: &[&str] = &["maps.example", "untrusted.example"];
        assert!(allowed("https://MAPS.example/", Some(hosts), false));
        assert!(!allowed("https://other.example/", Some(hosts), false));
        // Listed, but the lxapp does not trust it.
        assert!(!allowed("https://untrusted.example/", Some(hosts), false));
        assert!(!allowed("https://maps.example/", Some(&[]), false));
    }

    #[test]
    fn source_resolver_distinguishes_source_error_from_not_granted() {
        let tmp = std::env::temp_dir().join("lx_embed_doc_test.html");
        std::fs::write(&tmp, b"<!doctype html><title>ok</title>").unwrap();

        let resolve = |src: &str, dev: bool| {
            let tmp = tmp.clone();
            resolve_embedded_source(
                src,
                None,
                dev,
                |host| host == "maps.example",
                move |path| {
                    if path == "pages/pick/map.html" || path == "lx://userdata/map.html" {
                        Ok(tmp.clone())
                    } else {
                        Err(lingxia_error::Error::not_found(path.to_string()))
                    }
                },
            )
        };

        assert_eq!(
            resolve("https://maps.example/pick?z=12#31,121", false).unwrap(),
            ResolvedEmbeddedSource::Network {
                url: "https://maps.example/pick?z=12#31,121".to_string(),
                author_base: "https://maps.example/pick?z=12".to_string(),
                fragment: Some("31,121".to_string()),
            }
        );
        assert_eq!(
            resolve("https://evil.example/pick", false)
                .unwrap_err()
                .code,
            EmbeddedErrorCode::NotGranted
        );
        assert_eq!(
            resolve("http://maps.example/pick", false).unwrap_err().code,
            EmbeddedErrorCode::Source
        );
        assert_eq!(
            resolve("tel:10086", true).unwrap_err().code,
            EmbeddedErrorCode::Source
        );
        assert_eq!(
            resolve("pages/pick/missing.html", false).unwrap_err().code,
            EmbeddedErrorCode::Source
        );
        assert_eq!(
            resolve("pages/pick/map.html?mode=dark#1,2", false).unwrap(),
            ResolvedEmbeddedSource::LocalFile {
                author_base: "pages/pick/map.html?mode=dark".to_string(),
                file_path: tmp.clone(),
                query: Some("mode=dark".to_string()),
                fragment: Some("1,2".to_string()),
            }
        );
        assert_eq!(
            resolve("lx://userdata/map.html#anchor", false).unwrap(),
            ResolvedEmbeddedSource::LocalFile {
                author_base: "lx://userdata/map.html".to_string(),
                file_path: tmp.clone(),
                query: None,
                fragment: Some("anchor".to_string()),
            }
        );

        assert_eq!(
            resolve("https://embed-1.lx-local.invalid/doc", false)
                .unwrap_err()
                .code,
            EmbeddedErrorCode::Source
        );
        assert!(!allowed("https://embed-1.lx-local.invalid/doc", None, true));

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn pinned_local_file_serves_only_its_own_url_and_maps_public_fragment() {
        let pinned = PinnedLocalFile {
            scheme: LocalOriginScheme::Lx,
            embed_host: "embed-7".to_string(),
            file_path: PathBuf::from("/tmp/map.html"),
            mime_type: "text/html".to_string(),
            author_base: "pages/pick/map.html?k=1".to_string(),
        };
        let url = pinned.internal_url(Some("k=1"), Some("31,121"));
        assert_eq!(url, "lx://embed-7/doc?k=1#31,121");
        let uri: http::Uri = "lx://embed-7/doc?k=1".parse().unwrap();
        assert!(pinned.matches_uri(&uri));
        assert!(!pinned.matches_uri(&"lx://embed-7/other.html".parse().unwrap()));
        assert!(!pinned.matches_uri(&"lx://embed-8/doc".parse().unwrap()));
        assert!(!pinned.matches_uri(&"lx://lxapp/pages/pick/map.html".parse().unwrap()));
        assert_eq!(
            pinned.public_url("lx://embed-7/doc?k=1#99,88"),
            "pages/pick/map.html?k=1#99,88"
        );

        let android_pinned = PinnedLocalFile {
            scheme: LocalOriginScheme::HttpsInvalid,
            embed_host: "embed-7".to_string(),
            file_path: PathBuf::from("/tmp/map.html"),
            mime_type: "text/html; charset=utf-8".to_string(),
            author_base: "embed/demo.html".to_string(),
        };
        assert_eq!(
            android_pinned.internal_url(None, Some("sec")),
            "https://embed-7.lx-local.invalid/doc#sec"
        );
        assert!(android_pinned.matches_url("https://embed-7.lx-local.invalid/doc#sec"));
        assert!(!android_pinned.matches_url("https://embed-7.lx-local.invalid/other"));
        assert!(!android_pinned.matches_url("https://embed-8.lx-local.invalid/doc"));
        assert_eq!(
            android_pinned.public_url("https://embed-7.lx-local.invalid/doc#sec"),
            "embed/demo.html#sec"
        );
    }

    #[test]
    fn embedded_pages_hear_only_with_the_lxapps_microphone_grant() {
        use crate::lxapp::{AppSessionClass, LxApp, register_synthetic_lxapp};
        use std::sync::Arc;
        let root = tempfile::tempdir().unwrap();
        let dir = |name: &str| root.path().join(name).display().to_string();
        let platform =
            lingxia_platform::Platform::new(dir("data"), dir("cache"), "en-US".to_string());
        let platform = Arc::new(platform.unwrap());
        let workers = crate::appservice::LxAppWorkers::init(1).unwrap();
        let hears = |privilege: &str| {
            let id = format!("app.lingxia.embed-hears.{}", uuid::Uuid::new_v4());
            register_synthetic_lxapp(id.clone());
            let class = AppSessionClass::StandardApp;
            let mut guest = LxApp::new_with_session_class_for_test(
                id,
                Arc::clone(&platform),
                Arc::clone(&workers),
                class,
            )
            .unwrap();
            guest.grant_permissions_for_test(crate::provider::LxAppPermissions::privileges([
                privilege,
            ]));
            may_hear(&guest)
        };
        assert!(hears("microphone"));
        assert!(!hears("downloads"));
    }

    #[test]
    fn permission_origin_requires_matching_top_level_allowed_origin() {
        let allow = |origin: &str, main: Option<bool>, top: Option<&str>| {
            permission_origin_allowed(origin, main, top, |u| u.starts_with("https://maps.example"))
        };
        assert!(allow(
            "https://maps.example:443",
            Some(true),
            Some("https://maps.example")
        ));
        assert!(allow(
            "https://maps.example",
            None,
            Some("https://maps.example")
        ));
        // Cross-origin iframe or subframe is always denied.
        assert!(!allow(
            "https://maps.example",
            Some(false),
            Some("https://maps.example")
        ));
        assert!(!allow(
            "https://ads.example",
            None,
            Some("https://maps.example")
        ));
        // Missing origin is denied.
        assert!(!allow("", Some(true), Some("https://maps.example")));
        assert!(!allow("null", Some(true), Some("https://maps.example")));
        // Pinned local file matches only its own isolated lx://embed-<id> origin.
        assert!(allow("lx://embed-5", Some(true), Some("lx://embed-5")));
        assert!(!allow("lx://embed-6", Some(true), Some("lx://embed-5")));
    }
}
